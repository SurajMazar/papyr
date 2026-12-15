# Draft pull request: paint pass-through transparency groups directly

**Not opened.** Waiting for the owner's go-ahead. The commit is on the local
branch `non-isolated-pass-through` of a hayro clone, on top of `7bf0106`, and
saved as [hayro-pass-through-groups.patch](hayro-pass-through-groups.patch).

---

**Title:** `hayro: Paint non-isolated groups without an effect of their own directly`

hayro's renderer draws every transparency group in an isolated layer and
ignores the group's `/I` and `/K` entries. For a non-isolated group, objects
inside it that use a blend mode are then blended against a transparent
backdrop instead of the page below.

A common case is the appearance stream of a highlight annotation: a form
XObject with `/Group << /S /Transparency >>` (no `/I`, so non-isolated) that
fills the highlighted area with `/BM /Multiply`. Drawn in an isolated layer,
the multiply has nothing to multiply with, and the highlight covers the text
instead of tinting it (pdf.js's `issue13242`).

A non-isolated, non-knockout group whose own opacity is 1, blend mode is
`Normal` and soft mask is absent composites exactly like its contents painted
straight onto the backdrop (ISO 32000-2, 11.4.8). The renderer now skips the
layer for such groups and records whether it pushed one, so the matching pop
stays balanced. Groups with an opacity, a blend mode, a soft mask, `/I true`
or `/K true` are drawn as before.

Images go through the same path with `isolated = false`, so an image without
an opacity, blend mode or soft mask no longer gets a layer of its own either.

`issue13242` changes, which needs a new reference image.
