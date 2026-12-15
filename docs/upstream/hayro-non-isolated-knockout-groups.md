# Draft issue: non-isolated and knockout groups with effects

**Not opened.** Waiting for the owner's go-ahead. Search hayro's issues for an
existing one first: none matched "knockout" or "isolated" on 2026-12-15.

---

**Title:** Non-isolated and knockout transparency groups

hayro draws every transparency group in an isolated layer, and its README
lists isolated and knockout groups as unsupported. The pass-through case (a
non-isolated, non-knockout group with no opacity, blend mode or soft mask)
can be drawn without a layer (PR …). The rest needs compositing that
vello_cpu's layers do not offer today:

- **Non-isolated groups with an effect** (an opacity, a blend mode or a soft
  mask on the group): the group starts from a copy of the backdrop, and when
  it is popped, the backdrop's contribution is removed before the group is
  composited (ISO 32000-2, 11.4.8, the group compositing formula).
- **Knockout groups:** each object in the group composites with the group's
  initial backdrop, not with the objects before it (11.4.9). pdf.js's
  `knockout_blend_multiply` and `knockout_nested_group_alpha` show both.

Would you take a design for this in vello_cpu (a layer that starts from its
backdrop and a knockout mode for layers), or would you rather keep it in
hayro? Happy to work on either.
