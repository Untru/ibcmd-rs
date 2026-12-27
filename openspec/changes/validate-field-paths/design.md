# Field identity

The enclosing IR object supplies the owner UUID. The completed index resolves its qualified name. A field list contains independent references to that owner. A link contains an ordered sequence of segments. A relative code identifies a standard attribute on the owner or the preceding tabular section. A zero tag with a UUID identifies a field, section or dimension. Looking up only the final UUID permits a field in a different section to silently replace the stored section.

Keep the stored segments through the indexing pass. Direct readers use the same projection. A local section followed by a local field requires matching ancestry. A path to an external child keeps its raw segments, while a reference to a whole object can still project to its name. Extensions may inherit targets absent from the local index. Applying field-list restrictions to all links would reject supported cross-object links.

Characteristic type fields bind to `types_from` and value fields bind to `values_from`. Check named markers before encoding because their original owner cannot be recovered from a relative code. Preserve detached characteristic markers and the existing typed-value interface for `ChoiceParameters` and `TypesFilterValue`.

## Accounting dimensions

The shared writer from #1430 and #1354 maps both `ExtDimensionN` and `ExtDimensionTypeN` for N in 1 through 3 to an index and a class UUID. Index zero is distinct from an ordinary field UUID by its class. Keep the raw class pair on projection. At fixture revision `e8f9acadd3e3525812bcaa44693cd25e71905404` the native XML scan found no DataPath naming either series. Standard-attribute declarations alone do not establish the native spelling of such a link. The six round trips in `external_dimension_paths_and_accounting_classes_remain_raw` are synthetic.
