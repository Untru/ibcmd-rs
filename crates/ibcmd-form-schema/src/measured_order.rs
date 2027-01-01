//! Insertion order for XML 2.20. The common runs follow morph1c's
//! formats-xml/src/form/write/native_order.rs, with Designer spellings
//! (notably Unavalable, URL and AutoRefreshPeriod). Never sort a collection
//! or change the relative order of children emitted by the typed codecs.

/// The writer starts each direct child on its own line at exactly
/// this indentation. Only inspect those line starts for insertion.
/// The finished document is parsed once, in measurement_checks.
pub fn siblings(xml: &str, indent: usize) -> Option<Vec<(&str, usize)>> {
    let parent = "\t".repeat(indent.saturating_sub(1));
    let mut children = Vec::new();
    let mut offset = 0;
    for line in xml.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let Some(content) = line.strip_prefix(&parent) else {
            continue;
        };
        if content.starts_with("</") {
            children.push(("", start));
            return Some(children);
        }
        if let Some(open) = content.strip_prefix("\t<")
            && !open.starts_with('/')
        {
            let end = open.find([' ', '/', '>'])?;
            children.push((&open[..end], start));
        }
    }
    None
}

const FIELD: &str = "DataPath Visible UserVisible DefaultItem Enabled ReadOnly SkipOnInput
    Title TitleTextColor TitleBackColor TitleFont TitleLocation TitleHeight ToolTip ToolTipRepresentation
    WarningOnEditRepresentation WarningOnEdit Shortcut CommandSet HorizontalAlign VerticalAlign
    GroupHorizontalAlign GroupVerticalAlign EditMode AutoEditMode FixingInTable CellHyperlink
    AutoCellHeight ShowInHeader HeaderPicture HeaderHorizontalAlign ShowInFooter FooterDataPath
    FooterText FooterTextColor FooterBackColor FooterFont FooterPicture FooterHorizontalAlign
    OnMainServerUnavalableBehavior MarkRequiredComplete AppearanceInCard FixInCard ShowInCard
    ShowTitleInCard WidthInCard AutoWidthInTable CellMark CellHyperlinkDisplayVariant
    CellHyperlinkRepresentation";
const SIZE: &str = "Width AutoMaxWidth MaxWidth MinWidth Height AutoMaxHeight MaxHeight
    HorizontalStretch VerticalStretch";
const GROUP: &str = "Visible UserVisible Enabled ReadOnly EnableContentChange Title TitleTextColor
    TitleFont ToolTip ToolTipRepresentation Shortcut Width Height HorizontalStretch VerticalStretch
    GroupHorizontalAlign GroupVerticalAlign";
const SERVICES: &str = "ContextMenu AutoCommandBar ExtendedTooltip Events ChildItems";

fn order(tag: &str) -> [&'static str; 3] {
    match tag {
        "Button" => ["Type Visible UserVisible TitleHeight Representation DefaultButton SkipOnInput
            Enabled DefaultItem OnlyInAllActions", SIZE, "GroupHorizontalAlign GroupVerticalAlign
            PlacementArea Check CommandName Parameter DataPath TextColor BackColor BorderColor Font
            Shortcut Picture Title ToolTipRepresentation RepresentationInContextMenu Shape
            ShapeRepresentation PictureLocation LocationInCommandBar CommandUniqueness
            OnMainServerUnavalableBehavior ShowAsCard BackPicture BackPictureEffect
            CardPictureAndTitleAlign PictureHeight ButtonImportance"],
        "Table" => ["Representation Visible UserVisible TitleLocation TitleHeight CommandBarLocation
            Autofill Enabled ReadOnly SkipOnInput DefaultItem ChangeRowSet ChangeRowOrder Width
            AutoMaxWidth MaxWidth MinWidth Height AutoMaxHeight MaxHeight HeightInTableRows
            HeightControlVariant AutoMaxRowsCount MaxRowsCount ChoiceMode MultipleChoice RowInputMode
            SelectionMode RowSelectionMode Header HeaderHeight Footer FooterHeight HorizontalScrollBar
            VerticalScrollBar HorizontalLines VerticalLines UseAlternationRowColor AutoInsertNewRow
            AutoAddIncomplete AutoMarkIncomplete MarkRequiredComplete SearchOnInput InitialListView
            InitialTreeView Output HorizontalStretch VerticalStretch EnableStartDrag EnableDrag FileDragMode
            DataPath RowPictureDataPath RowsPicture TextColor BackColor BorderColor Font Title
            TitleTextColor TitleFont Shortcut CommandSet ToolTip ToolTipRepresentation SearchStringLocation
            ViewStatusLocation SearchControlLocation ViewMode SettingsNamedItemDetailedRepresentation
            GroupHorizontalAlign GroupVerticalAlign RefreshRequest CurrentRowUse BehaviorOnHorizontalCompression
            OnMainServerUnavalableBehavior AutoRefresh AutoRefreshPeriod Period ChoiceFoldersAndItems
            RestoreCurrentRow TopLevelParent ShowRoot AllowRootChoice UpdateOnDataChange
            UserSettingsGroup AllowGettingCurrentRowURL RowFilter", "", ""],
        "AutoCommandBar" | "ContextMenu" => [GROUP, "HorizontalAlign Autofill CommandSource", ""],
        "ButtonGroup" => [GROUP, "Representation PlacementArea CommandSource", ""],
        "Popup" => [GROUP, "Picture Representation PlacementArea CommandSource Shape ShapeRepresentation
            Importance BackColor BorderColor", ""],
        "ColumnGroup" => [GROUP, "Group ShowTitle TitleBackColor ShowInHeader HeaderDataPath
            HeaderHorizontalAlign HeaderFormat HeaderPicture FixingInTable", ""],
        "LabelDecoration" | "PictureDecoration" => ["Visible UserVisible Enabled", SIZE,
            "SkipOnInput TextColor Font Shortcut Title ToolTip ToolTipRepresentation GroupHorizontalAlign
            GroupVerticalAlign OnMainServerUnavalableBehavior Hyperlink HorizontalAlign VerticalAlign
            TitleHeight BackColor PictureSize BackgroundShowMode PictureColor Zoomable ImageScale
            NonselectedPictureText EnableStartDrag EnableDrag Picture BorderColor Border FileDragMode"],
        "SearchControlAddition" | "SearchStringAddition" | "ViewStatusAddition" => [
            "Visible UserVisible Enabled ToolTipRepresentation AdditionSource Title ToolTip
            GroupHorizontalAlign GroupVerticalAlign Width AutoMaxWidth MaxWidth MinWidth HorizontalStretch
            HorizontalLocation BackColor ButtonColor TextColor TitleTextColor BorderColor Font TitleFont
            Border PlacementArea", "", ""],
        "CheckBoxField" => [FIELD, "CheckBoxType TumblerRepresentation ThreeState BorderColor
            BackColor TextColor Font EditFormat ItemTitleHeight ItemWidth ItemHeight EqualItemsWidth
            HorizontalStretch", ""],
        "RadioButtonField" => [FIELD, "RadioButtonType TumblerRepresentation ItemWidth ItemHeight
            ItemTitleHeight ColumnsCount EqualColumnsWidth ChoiceList HorizontalStretch Font TextColor
            BackColor BorderColor Orientation", ""],
        "InputField" => [FIELD, SIZE, "Wrap PasswordMode MultiLine ExtendedEdit MarkNegatives
            DropListButton ChoiceButton ChoiceButtonRepresentation ClearButton SpinButton OpenButton
            CreateButton Mask ListChoiceMode MultipleValuesFont MultipleValuesTextColor MultipleValuesBackColor
            AllowInputEmptyMultipleValues AllowMultipleValuesDuplicates ExtendedEditMultipleValues
            MultipleValuePictureSize MultipleValuePictureShape ShowCheckBoxesInDropList MultipleValuesHyperlink
            MultipleValuesPicture MultipleValueDataPath MultipleValuePictureDataPath MultipleValuePresentDataPath
            AutoChoiceIncomplete QuickChoice ChoiceFoldersAndItems Format EditFormat AutoMarkIncomplete
            ChooseType IncompleteChoiceMode TypeDomainEnabled TextEdit EditTextUpdate MinValue MaxValue
            ChoiceButtonPicture ChoiceForm ChoiceParameterLinks ChoiceParameters AvailableTypes ChoiceList
            ChoiceListButton ChoiceListHeight DropListWidth TextColor BackColor BorderColor Font TypeLink
            HeightControlVariant AutoShowClearButtonMode AutoShowOpenButtonMode AutoCorrectionOnTextInput
            SpellCheckingOnTextInput AutoCapitalizationOnTextInput SpecialTextInputMode AutofillHint
            OnScreenKeyboardReturnKeyText InputHint ChoiceHistoryOnInput DropListHint"],
        "PictureField" => [FIELD, SIZE, "PictureSize Zoomable ImageScale Hyperlink NonselectedPictureText
            EnableStartDrag EnableDrag ValuesPicture TextColor BorderColor Border Font FileDragMode"],
        "SpreadSheetDocumentField" => [FIELD, SIZE, "ShowGrid ShowHeaders PointerType CellActionsButtonViewMode
            SpreadsheetDocumentMultipleSelectionPanelViewMode VerticalScrollBar HorizontalScrollBar
            BlackAndWhiteView Protection SelectionShowMode DrawingSelectionShowMode Output Edit ShowGroups
            EnableStartDrag ShowCellNames ShowRowAndColumnNames EnableDrag BorderColor ViewScalingMode"],
        "CalendarField" => [FIELD, SIZE, "SelectionMode ShowCurrentDate CalendarNavigation
            BeginOfRepresentationPeriod EndOfRepresentationPeriod EnableStartDrag EnableDrag Font
            BorderColor Border ShowMonthsPanel WidthInMonths HeightInMonths"],
        "PlannerField" => [FIELD, SIZE, "EnableStartDrag EnableDrag TimeScaleItemHyperlink
            DimensionItemHyperlink WrappedTimeScaleHeaderHyperlink"],
        "LabelField" => [FIELD, SIZE, "MarkNegatives Format Hiperlink PasswordMode Border
            BorderColor TextColor BackColor Font UseCopy"],
        "ProgressBarField" => [FIELD, SIZE, "MinValue MaxValue Orientation Representation
            ShowPercent BorderColor"],
        "GanttChartField" => [FIELD, SIZE, "TableLocation ValuesSelectionMode IntervalsSelectionMode
            ShowHorizontalLinesFlag ShowVerticalLinesFlag"],
        "PDFDocumentField" => [FIELD, SIZE, "Output BorderColor ViewStatusLocation"],
        "HTMLDocumentField" => [FIELD, SIZE, "Output BorderColor Border"],
        "TrackBarField" => [FIELD, SIZE, "MinValue MaxValue Step LargeStep MarkingStep Orientation
            MarkingAppearance BorderColor"],
        _ => [FIELD, SIZE, "Output TextColor BackColor BorderColor Font"],
    }
}

fn names(tag: &str) -> impl Iterator<Item = &'static str> {
    order(tag)
        .into_iter()
        .chain([SERVICES])
        .flat_map(str::split_ascii_whitespace)
}

pub fn rank(tag: &str, name: &str) -> Option<usize> {
    names(tag).position(|child| child == name)
}

/// The tooltip is a service owner outside the isolated slot sweeps.
pub const TOOLTIP: &str = "ExtendedTooltip";

/// Modern controls inherit the measured header and service anchors. In both
/// 8.5 builds hyperlink representation precedes display variant.
pub fn modern(
    tag: &str,
    base: Option<std::borrow::Cow<'static, [&'static str]>>,
    properties: impl Iterator<Item = &'static str>,
) -> Option<std::borrow::Cow<'static, [&'static str]>> {
    use std::borrow::Cow;
    let field = ibcmd_format_schema::form_v85_rules::FORM_FIELD_TAGS.contains(&tag);
    let mut order = if field || tag == "Button" {
        let mut names: Vec<_> = names(tag).collect();
        if field {
            let representation = names
                .iter()
                .position(|&n| n == "CellHyperlinkRepresentation")?;
            let display = names
                .iter()
                .position(|&n| n == "CellHyperlinkDisplayVariant")?;
            names.swap(representation, display);
        }
        for &name in base.as_deref().unwrap_or_default() {
            if !names.contains(&name) {
                insert_before(&mut names, "ContextMenu", name);
            }
        }
        names
    } else {
        base.unwrap_or_default().into_owned()
    };
    let anchor = match tag {
        "Form" => "UseForFoldersAndItems",
        "Table" => "RowFilter",
        _ if field => "ContextMenu",
        _ => "ExtendedTooltip",
    };
    // Both sweeps place the scales before UseForFoldersAndItems. The
    // multi-property anchors come from the native 2.21 and 2.22 sibling
    // census (form-slots-85.md). Keep 2.20's FIELD and rank unchanged.
    let additions: &[(&'static str, &str)] = match tag {
        "Form" => &[
            ("ChildrenAlign", "AutoFillCheck"),
            ("CreateButtonsGroupPicture", anchor),
            ("Scale", anchor),
            ("ScaleVariant", anchor),
        ],
        "Table" => &[
            ("SaveColors", anchor),
            ("IconSaveColorsKey", anchor),
            ("ShapeSaveColorsKey", anchor),
            ("MinWidth", "Height"),
            ("OnMainServerUnavalableBehavior", "MobileDeviceTableType"),
            ("MaxCardHeight", anchor),
            ("CardBehaviorOnVerticalCompression", anchor),
            ("BehaviorOnHorizontalCompression", anchor),
        ],
        "Page" => &[
            ("GroupVerticalAlign", "Group"),
            ("ChildItemsTitleLocation", "ShowTitle"),
        ],
        "Popup" => &[("Height", "ShapeRepresentation")],
        TOOLTIP => &[("MaxHeight", "Title"), ("Border", anchor)],
        "GanttChartField" => &[("Table", "Events")],
        "PDFDocumentField" => &[("ViewStatusAddition", "Events")],
        "UsualGroup" => &[
            ("ChildItemsTitleLocation", "ShowLeftMargin"),
            ("BackPictureEffect", "Hyperlink"),
            ("CardRepresentationType", "Hyperlink"),
            ("BackPicture", "ExtendedTooltip"),
            ("CollapsedRepresentationItem", "ExtendedTooltip"),
        ],
        _ => &[],
    };
    for &(name, before) in additions {
        order.retain(|&existing| existing != name);
        insert_before(&mut order, before, name);
    }
    for name in properties {
        if !order.contains(&name) {
            insert_before(&mut order, anchor, name);
        }
    }
    if field {
        order.retain(|&name| name != "AutoEditMode");
        let mark = order
            .iter()
            .position(|&name| name == "MarkRequiredComplete")?;
        order.insert(mark + 1, "AutoEditMode");
    }
    Some(Cow::Owned(order))
}

fn insert_before(order: &mut Vec<&'static str>, anchor: &str, name: &'static str) {
    let at = order
        .iter()
        .position(|&n| n == anchor)
        .unwrap_or(order.len());
    order.insert(at, name);
}
