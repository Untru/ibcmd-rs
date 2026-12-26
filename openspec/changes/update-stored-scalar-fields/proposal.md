# Apply explicit scalar edits to saved descriptors through the format schema

## Why

The #1496 measurement read 14,450 stored values but only 17 of 163 edits per profile survived. The existing descriptor route can edit a header while leaving a declared owner value unchanged. The final export check then refuses publication. #1500 extends the stored edit path of #1437.

## What changes

Use the selected schema revision to patch explicitly supplied ordinary owner scalars. Verify the result against saved fixture variants. Keep the independent readback guard and the existing routes for other shapes. Document how the historical inventory relates to the current controls.
