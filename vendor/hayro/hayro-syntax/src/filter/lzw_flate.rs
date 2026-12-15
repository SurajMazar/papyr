pub(crate) mod flate {
    use crate::filter::predictor;
    use crate::object::Dict;
    use crate::object::dict::keys::{BITS_PER_COMPONENT, COLORS, COLUMNS, PREDICTOR};
    use crate::object::stream::{FilterResult, ImageData, ImageDecodeParams};
    use alloc::vec::Vec;

    /// `size_hint` is the expected decoded length, when known.
    pub(crate) fn decode(
        data: &[u8],
        params: &Dict<'_>,
        size_hint: Option<usize>,
    ) -> Option<Vec<u8>> {
        let data = zlib_body(data).unwrap_or(data);
        // Deflate expands at most 1032 times, so a false hint cannot reserve more.
        let hint = size_hint
            .map(|h| h.min(data.len().saturating_mul(1032)).saturating_add(64))
            .unwrap_or(0);
        // Broken encoders can refer to data before the start, which should read as zeros.
        let decoded = inflate(data, false, hint)
            .or_else(|_| inflate(data, true, hint))
            .unwrap_or_else(|partial| partial);
        predictor::apply(decoded, params)
    }

    const WINDOW_SIZE: usize = 32 * 1024;

    /// Inflates a stream a buffer at a time.
    #[cfg(feature = "unsafe")]
    struct Inflater<'a> {
        input: &'a [u8],
        state: zlib_rs::Inflate,
    }

    #[cfg(feature = "unsafe")]
    impl<'a> Inflater<'a> {
        fn new(input: &'a [u8]) -> Self {
            Self {
                input,
                state: zlib_rs::Inflate::new(false, 15),
            }
        }

        /// Fills `out` and returns how much was written and whether the stream ended.
        fn next(&mut self, out: &mut [u8]) -> Option<(usize, bool)> {
            use zlib_rs::{InflateFlush, Status};

            let (total_in, total_out) = (self.state.total_in(), self.state.total_out());
            let status = self
                .state
                .decompress(self.input, out, InflateFlush::NoFlush)
                .ok()?;
            let consumed = (self.state.total_in() - total_in) as usize;
            let written = (self.state.total_out() - total_out) as usize;
            self.input = self.input.get(consumed..).unwrap_or_default();
            match status {
                Status::StreamEnd => Some((written, true)),
                _ if consumed != 0 || written != 0 => Some((written, false)),
                _ => None,
            }
        }
    }

    #[cfg(not(feature = "unsafe"))]
    use alloc::boxed::Box;

    #[cfg(not(feature = "unsafe"))]
    struct Inflater<'a> {
        input: &'a [u8],
        state: Box<miniz_oxide::inflate::stream::InflateState>,
    }

    #[cfg(not(feature = "unsafe"))]
    impl<'a> Inflater<'a> {
        fn new(input: &'a [u8]) -> Self {
            Self {
                input,
                state: miniz_oxide::inflate::stream::InflateState::new_boxed(
                    miniz_oxide::DataFormat::Raw,
                ),
            }
        }

        fn next(&mut self, out: &mut [u8]) -> Option<(usize, bool)> {
            use miniz_oxide::{MZFlush, MZStatus};

            let result = miniz_oxide::inflate::stream::inflate(
                &mut self.state,
                self.input,
                out,
                MZFlush::None,
            );
            self.input = &self.input[result.bytes_consumed..];
            match result.status {
                Ok(MZStatus::StreamEnd) => Some((result.bytes_written, true)),
                Ok(_) if result.bytes_consumed != 0 || result.bytes_written != 0 => {
                    Some((result.bytes_written, false))
                }
                _ => None,
            }
        }
    }

    /// Averages each run of `factor` columns of summed rows into an output pixel.
    fn reduce<const N: usize>(
        sums: &[u16],
        target: &mut [u8],
        factor: usize,
        width: usize,
        rows: usize,
    ) {
        let (sums, _) = sums.as_chunks::<N>();
        let (target, _) = target.as_chunks_mut::<N>();
        for (x, (block, pixel)) in sums.chunks(factor).zip(target).enumerate() {
            let count = (rows * (width - x * factor).min(factor)) as u32;
            let mut total = [0_u32; N];
            for sample in block {
                for c in 0..N {
                    total[c] += u32::from(sample[c]);
                }
            }
            for c in 0..N {
                pixel[c] = ((total[c] + count / 2) / count) as u8;
            }
        }
    }

    /// Decodes an 8-bit image drawn at most half as large straight to a box-filtered
    /// copy, a row at a time, so the full-size samples are never held. Leaves
    /// anything unusual, damaged streams included, to [`decode`].
    pub(crate) fn decode_scaled(
        data: &[u8],
        params: &Dict<'_>,
        image_params: &ImageDecodeParams,
    ) -> Option<FilterResult<'static>> {
        let (target_width, target_height) = image_params.target_dimension?;
        let n = usize::from(image_params.num_components?);
        if image_params.bpc != Some(8) || image_params.is_indexed || !(1..=4).contains(&n) {
            return None;
        }
        let (width, height) = (image_params.width as usize, image_params.height as usize);
        let factor = (width / (target_width.max(1) as usize))
            .min(height / (target_height.max(1) as usize))
            .min(16);
        if factor < 2 {
            return None;
        }

        let predictor = params.get::<u32>(PREDICTOR).unwrap_or(1);
        let png = match predictor {
            1 => false,
            10..=15 => true,
            _ => return None,
        };
        if png
            && (params.get::<usize>(COLORS).unwrap_or(1) != n
                || params.get::<usize>(BITS_PER_COMPONENT).unwrap_or(8) != 8
                || params.get::<usize>(COLUMNS).unwrap_or(1) != width)
        {
            return None;
        }

        let row_len = width.checked_mul(n)?;
        let stride = row_len + usize::from(png);
        let (out_width, out_height) = (width.div_ceil(factor), height.div_ceil(factor));
        let out_row = out_width * n;
        let mut out = alloc::vec![0_u8; out_row.checked_mul(out_height)?];
        // At most 16 rows of 255 per entry, so u16 cannot overflow.
        let mut sums = alloc::vec![0_u16; row_len];
        let mut row = alloc::vec![0_u8; stride];
        let mut previous = alloc::vec![0_u8; row_len];
        let mut buffer = alloc::vec![0_u8; 128 * 1024];
        let mut filled = 0;
        let mut y = 0;

        let data = zlib_body(data).unwrap_or(data);
        let mut inflater = Inflater::new(data);
        let mut finished = false;

        while y < height {
            if finished {
                return None;
            }
            let (written, done) = inflater.next(&mut buffer)?;
            finished = done;

            let mut produced = &buffer[..written];
            while !produced.is_empty() && y < height {
                let take = (stride - filled).min(produced.len());
                row[filled..filled + take].copy_from_slice(&produced[..take]);
                produced = &produced[take..];
                filled += take;
                if filled < stride {
                    break;
                }
                filled = 0;

                let samples = if png {
                    let (filter, current) = row.split_first_mut()?;
                    if let Some(filter) = crate::filter::png::RowFilter::from_u8(*filter) {
                        crate::filter::png::unfilter_row(filter, n, &previous, current);
                    }
                    previous.copy_from_slice(current);
                    &previous[..]
                } else {
                    &row[..]
                };

                for (sum, &value) in sums.iter_mut().zip(samples) {
                    *sum += u16::from(value);
                }

                y += 1;
                if y % factor == 0 || y == height {
                    let rows = (y - 1) % factor + 1;
                    let out_y = (y - 1) / factor;
                    let target = &mut out[out_y * out_row..(out_y + 1) * out_row];
                    match n {
                        1 => reduce::<1>(&sums, target, factor, width, rows),
                        3 => reduce::<3>(&sums, target, factor, width, rows),
                        4 => reduce::<4>(&sums, target, factor, width, rows),
                        _ => reduce::<2>(&sums, target, factor, width, rows),
                    }
                    sums.fill(0);
                }
            }
        }

        Some(FilterResult {
            data: alloc::borrow::Cow::Owned(out),
            image_data: Some(ImageData {
                alpha: None,
                color_space: None,
                bits_per_component: 8,
                width: out_width as u32,
                height: out_height as u32,
            }),
        })
    }

    fn zlib_body(data: &[u8]) -> Option<&[u8]> {
        let [cmf, flg, body @ ..] = data else {
            return None;
        };

        ((cmf & 0x0f) == 0x08
            && (u16::from(*cmf) << 8 | u16::from(*flg)).is_multiple_of(31)
            && (flg & 0x20) == 0)
            .then_some(body)
    }

    #[cfg(feature = "unsafe")]
    fn inflate(mut data: &[u8], zero_window: bool, hint: usize) -> Result<Vec<u8>, Vec<u8>> {
        use zlib_rs::{Inflate, InflateFlush, Status};

        static ZEROS: [u8; WINDOW_SIZE] = [0; WINDOW_SIZE];

        // TODO: Reuse the inflater across streams instead of allocating its state for each one.
        let mut inflate = Inflate::new(false, 15);
        if zero_window {
            inflate.set_dictionary(&ZEROS).ok();
        }
        let mut out = Vec::new();
        let mut written = 0;
        let initial = data.len().clamp(512, WINDOW_SIZE).max(hint);

        loop {
            out.resize((out.len() * 2).max(initial), 0);

            let (total_in, total_out) = (inflate.total_in(), inflate.total_out());
            let result = inflate.decompress(data, &mut out[written..], InflateFlush::Finish);
            let consumed = (inflate.total_in() - total_in) as usize;
            let produced = (inflate.total_out() - total_out) as usize;
            written += produced;
            data = data.get(consumed..).unwrap_or_default();

            match result {
                Ok(Status::Ok | Status::BufError) if consumed != 0 || produced != 0 => {}
                Ok(_) => {
                    out.truncate(written);
                    return Ok(out);
                }
                Err(_) => {
                    out.truncate(written);
                    return Err(out);
                }
            }
        }
    }

    #[cfg(not(feature = "unsafe"))]
    fn inflate(mut data: &[u8], zero_window: bool, hint: usize) -> Result<Vec<u8>, Vec<u8>> {
        use alloc::boxed::Box;
        use alloc::vec;
        use miniz_oxide::inflate::TINFLStatus;
        use miniz_oxide::inflate::core::inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        use miniz_oxide::inflate::core::{DecompressorOxide, decompress};

        let start = if zero_window { WINDOW_SIZE } else { 0 };
        let mut decompressor = Box::<DecompressorOxide>::default();
        let mut out = vec![0; start];
        let mut written = start;
        let initial = data.len().clamp(512, WINDOW_SIZE).max(start + hint);

        loop {
            out.resize((out.len() * 2).max(initial), 0);

            let (status, consumed, produced) = decompress(
                &mut decompressor,
                data,
                &mut out,
                written,
                TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
            );
            written += produced;
            data = data.get(consumed..).unwrap_or_default();

            if status != TINFLStatus::HasMoreOutput {
                out.truncate(written);
                out.drain(..start);

                return match status {
                    TINFLStatus::Done | TINFLStatus::FailedCannotMakeProgress => Ok(out),
                    _ => Err(out),
                };
            }
        }
    }
}

pub(crate) mod lzw {
    use crate::bit_reader::BitReader;
    use crate::filter::predictor;
    use crate::object::Dict;
    use crate::object::dict::keys::EARLY_CHANGE;
    use alloc::vec;
    use alloc::vec::Vec;

    pub(crate) fn decode(data: &[u8], params: &Dict<'_>) -> Option<Vec<u8>> {
        let early_change = params
            .get::<u8>(EARLY_CHANGE)
            .map(|e| e != 0)
            .unwrap_or(true);
        let decoded = decode_impl(data, early_change)?;

        predictor::apply(decoded, params)
    }

    const CLEAR_TABLE: usize = 256;
    const EOD: usize = 257;
    const MAX_ENTRIES: usize = 4096;
    const INITIAL_SIZE: u16 = 258;

    fn decode_impl(data: &[u8], early_change: bool) -> Option<Vec<u8>> {
        let mut table = Table::new(early_change);
        let mut bit_size = table.code_length();
        let mut reader = BitReader::new(data);
        let mut decoded = vec![];
        let mut prev = None;

        loop {
            let next = match reader.read(bit_size) {
                Some(code) => code as usize,
                None => {
                    return Some(decoded);
                }
            };

            match next {
                CLEAR_TABLE => {
                    table.clear();
                    prev = None;
                    bit_size = table.code_length();
                }
                EOD => return Some(decoded),
                new => {
                    if new > table.size() {
                        return None;
                    }

                    if new < table.size() {
                        let entry = table.get(new)?;
                        let first_byte = entry[0];
                        decoded.extend_from_slice(entry);

                        if let Some(prev_code) = prev {
                            table.register(prev_code, first_byte);
                        }
                    } else if new == table.size() && prev.is_some() {
                        let prev_code = prev.unwrap();
                        let prev_entry = table.get(prev_code)?;
                        let first_byte = prev_entry[0];

                        let new_entry = table.register(prev_code, first_byte)?;
                        decoded.extend_from_slice(new_entry);
                    } else {
                        return None;
                    }

                    bit_size = table.code_length();
                    prev = Some(new);
                }
            }
        }
    }

    struct Table {
        early_change: bool,
        entries: Vec<Option<Vec<u8>>>,
    }

    impl Table {
        fn new(early_change: bool) -> Self {
            let mut entries: Vec<_> = (0..=255).map(|b| Some(vec![b])).collect();

            entries.push(None);
            entries.push(None);

            Self {
                early_change,
                entries,
            }
        }

        fn push(&mut self, entry: Vec<u8>) -> Option<&[u8]> {
            if self.entries.len() >= MAX_ENTRIES {
                None
            } else {
                self.entries.push(Some(entry));
                self.entries.last()?.as_ref().map(|v| &**v)
            }
        }

        fn register(&mut self, prev: usize, new_byte: u8) -> Option<&[u8]> {
            let prev_entry = self.get(prev)?;

            let mut new_entry = Vec::with_capacity(prev_entry.len() + 1);
            new_entry.extend(prev_entry);
            new_entry.push(new_byte);
            self.push(new_entry)
        }

        fn get(&self, index: usize) -> Option<&[u8]> {
            self.entries.get(index)?.as_ref().map(|v| &**v)
        }

        fn clear(&mut self) {
            self.entries.truncate(INITIAL_SIZE as usize);
        }

        fn size(&self) -> usize {
            self.entries.len()
        }

        fn code_length(&self) -> u8 {
            const TEN: usize = 512;
            const ELEVEN: usize = 1024;
            const TWELVE: usize = 2048;

            let adjusted = self.entries.len() + (if self.early_change { 1 } else { 0 });

            if adjusted >= TWELVE {
                12
            } else if adjusted >= ELEVEN {
                11
            } else if adjusted >= TEN {
                10
            } else {
                9
            }
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
mod tests {
    use crate::filter::lzw_flate::{flate, lzw};
    use crate::object::FromBytes;
    use crate::object::Dict;

    #[test]
    fn decode_lzw() {
        let input = [0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01];
        let decoded = lzw::decode(&input, &Dict::default()).unwrap();

        assert_eq!(decoded, vec![45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
    }

    #[test]
    fn decode_flate_zlib() {
        let input = [
            0x78, 0x9c, 0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0x7, 0x0, 0x5, 0x8c, 0x1, 0xf5,
        ];

        let decoded = flate::decode(&input, &Dict::default(), None).unwrap();
        assert_eq!(decoded, b"Hello");
    }

    #[test]
    fn decode_flate() {
        let input = [0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0x7, 0x0];

        let decoded = flate::decode(&input, &Dict::default(), None).unwrap();
        assert_eq!(decoded, b"Hello");
    }

    /// Averages `factor` by `factor` blocks of a full decode, as the scaled decode should.
    fn box_filter(full: &[u8], width: usize, height: usize, n: usize, factor: usize) -> Vec<u8> {
        let (ow, oh) = (width.div_ceil(factor), height.div_ceil(factor));
        let mut out = vec![0; ow * oh * n];
        for oy in 0..oh {
            for ox in 0..ow {
                for c in 0..n {
                    let (mut total, mut count) = (0_u32, 0_u32);
                    for y in oy * factor..((oy + 1) * factor).min(height) {
                        for x in ox * factor..((ox + 1) * factor).min(width) {
                            total += u32::from(full[(y * width + x) * n + c]);
                            count += 1;
                        }
                    }
                    out[(oy * ow + ox) * n + c] = ((total + count / 2) / count) as u8;
                }
            }
        }
        out
    }

    #[test]
    fn decode_scaled_matches_box_filter() {
        use crate::object::stream::ImageDecodeParams;
        use miniz_oxide::deflate::compress_to_vec_zlib;

        let (width, height) = (37_usize, 23_usize);
        for n in [1_usize, 3, 4] {
            let samples: Vec<u8> = (0..width * height * n)
                .map(|i| (i * 37 % 251) as u8)
                .collect();
            for png in [false, true] {
                let raw: Vec<u8> = if png {
                    // Each row with a None filter byte, a valid PNG-predicted stream.
                    samples
                        .chunks(width * n)
                        .flat_map(|row| core::iter::once(0).chain(row.iter().copied()))
                        .collect()
                } else {
                    samples.clone()
                };
                let compressed = compress_to_vec_zlib(&raw, 6);
                let dict = if png {
                    alloc::format!("<< /Predictor 12 /Colors {n} /Columns {width} >>")
                } else {
                    alloc::format!("<< >>")
                };
                let params = Dict::from_bytes(dict.as_bytes()).unwrap();
                for (target, factor) in [((18, 11), 2), ((9, 5), 4), ((3, 1), 12)] {
                    let image = ImageDecodeParams {
                        is_indexed: false,
                        bpc: Some(8),
                        num_components: Some(n as u8),
                        target_dimension: Some(target),
                        width: width as u32,
                        height: height as u32,
                    };
                    let result = flate::decode_scaled(&compressed, &params, &image).unwrap();
                    let data = result.image_data.unwrap();
                    assert_eq!(
                        (data.width as usize, data.height as usize),
                        (width.div_ceil(factor), height.div_ceil(factor))
                    );
                    assert_eq!(
                        result.data.as_ref(),
                        box_filter(&samples, width, height, n, factor).as_slice(),
                        "n={n} png={png} factor={factor}"
                    );
                }
            }
        }
    }
}
