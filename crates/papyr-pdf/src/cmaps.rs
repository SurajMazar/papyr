//! The predefined CJK CMaps, supplied at run time.
//!
//! A CJK font that is not embedded, or embedded without its own encoding,
//! names one of Adobe's predefined CMaps (such as `GBK-EUC-H`) to map
//! character codes to glyphs. With the `embed-cmaps` feature hayro has them
//! built in (a 250 KB bundle). Without it, a host supplies each as a text CMap
//! when a page needs it; `tools/gen-cmaps` writes them out from hayro's bundle.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

use hayro::hayro_interpret::CMapResolverFn;
use hayro::hayro_interpret::hayro_cmap::CMapName;

/// The predefined CMaps a host can supply, by name.
pub const PREDEFINED_CMAPS: [&str; 63] = [
    "83pv-RKSJ-H",
    "90ms-RKSJ-H",
    "90ms-RKSJ-V",
    "90msp-RKSJ-H",
    "90msp-RKSJ-V",
    "90pv-RKSJ-H",
    "Add-RKSJ-H",
    "Add-RKSJ-V",
    "Adobe-CNS1-UCS2",
    "Adobe-GB1-UCS2",
    "Adobe-Japan1-UCS2",
    "Adobe-Korea1-UCS2",
    "B5pc-H",
    "B5pc-V",
    "CNS-EUC-H",
    "CNS-EUC-V",
    "ETen-B5-H",
    "ETen-B5-V",
    "ETenms-B5-H",
    "ETenms-B5-V",
    "EUC-H",
    "EUC-V",
    "Ext-RKSJ-H",
    "Ext-RKSJ-V",
    "GB-EUC-H",
    "GB-EUC-V",
    "GBK-EUC-H",
    "GBK-EUC-V",
    "GBK2K-H",
    "GBK2K-V",
    "GBKp-EUC-H",
    "GBKp-EUC-V",
    "GBpc-EUC-H",
    "GBpc-EUC-V",
    "H",
    "HKscs-B5-H",
    "HKscs-B5-V",
    "KSC-EUC-H",
    "KSC-EUC-V",
    "KSCms-UHC-H",
    "KSCms-UHC-HW-H",
    "KSCms-UHC-HW-V",
    "KSCms-UHC-V",
    "KSCpc-EUC-H",
    "UniCNS-UCS2-H",
    "UniCNS-UCS2-V",
    "UniCNS-UTF16-H",
    "UniCNS-UTF16-V",
    "UniGB-UCS2-H",
    "UniGB-UCS2-V",
    "UniGB-UTF16-H",
    "UniGB-UTF16-V",
    "UniJIS-UCS2-H",
    "UniJIS-UCS2-HW-H",
    "UniJIS-UCS2-HW-V",
    "UniJIS-UCS2-V",
    "UniJIS-UTF16-H",
    "UniJIS-UTF16-V",
    "UniKS-UCS2-H",
    "UniKS-UCS2-V",
    "UniKS-UTF16-H",
    "UniKS-UTF16-V",
    "V",
];

/// hayro's resolver hands out `&'static` bytes, so supplied CMaps live for
/// the rest of the process: each name is stored once, shared by every
/// document.
fn registry() -> &'static Mutex<HashMap<&'static str, &'static [u8]>> {
    static REGISTRY: OnceLock<Mutex<HashMap<&'static str, &'static [u8]>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

/// Stores a supplied CMap. Returns false, and keeps nothing, for a name
/// that is not one of [`PREDEFINED_CMAPS`].
pub(crate) fn add(name: &str, data: Vec<u8>) -> bool {
    let Some(&name) = PREDEFINED_CMAPS.iter().find(|&&n| n == name) else {
        return false;
    };
    let mut registry = registry().lock().unwrap();
    registry
        .entry(name)
        .or_insert_with(|| Box::leak(data.into_boxed_slice()));
    true
}

/// The CMaps a document asked for and did not get.
#[derive(Default)]
pub(crate) struct CMapRequests {
    missing: Mutex<BTreeSet<&'static str>>,
}

impl CMapRequests {
    pub(crate) fn take_missing(&self) -> Vec<&'static str> {
        std::mem::take(&mut *self.missing.lock().unwrap())
            .into_iter()
            .collect()
    }

    fn resolve(&self, name: CMapName<'_>) -> Option<&'static [u8]> {
        #[cfg(feature = "embed-cmaps")]
        if let Some(data) = hayro::hayro_interpret::hayro_cmap::load_embedded(name) {
            return Some(data);
        }
        let bytes = name.to_bytes();
        let name = PREDEFINED_CMAPS.iter().find(|n| n.as_bytes() == bytes)?;
        if let Some(&data) = registry().lock().unwrap().get(name) {
            return Some(data);
        }
        self.missing.lock().unwrap().insert(name);
        None
    }

    pub(crate) fn resolver(self: &Arc<Self>) -> CMapResolverFn {
        let requests = self.clone();
        Arc::new(move |name| requests.resolve(name))
    }
}
