use iced::widget::{combo_box, markdown, qr_code, text, text_editor};
use iced::{Alignment, Color, Length, Padding, Theme};
use uuid::Uuid;

use super::properties::*;
use crate::data_structures::types::type_implementations::*;
use crate::enum_builder::TypeSystem;

/// Unique identifier for widgets in the hierarchy
#[derive(Debug, Clone)]
pub enum PropertyChange {
    // Common properties
    WidgetName(String),
    Width(Length),
    Height(Length),
    MaxWidth(Option<f32>),
    MaxHeight(Option<f32>),
    Clip(bool),
    WidgetId(Option<String>),
    CustomStyle(Option<String>),
    MenuStyle(Option<String>),
    ActiveStyle(Option<String>),
    StyleConditionField(Option<String>),
    StyleConditionValue(Option<String>),

    // Draft Properties
    DraftFixedWidth(String),
    DraftFixedHeight(String),
    DraftFillPortionWidth(String),
    DraftFillPortionHeight(String),
    DraftTextColor(String),

    // Padding mode and convenience setters
    PaddingMode(PaddingMode),
    PaddingUniform(f32),    // Sets all sides to same value
    PaddingVertical(f32),   // Sets top and bottom
    PaddingHorizontal(f32), // Sets left and right
    PaddingTop(f32),
    PaddingRight(f32),
    PaddingBottom(f32),
    PaddingLeft(f32),

    // Container properties
    AlignX(ContainerAlignX),
    AlignY(ContainerAlignY),
    ContainerSizingMode(ContainerSizingMode),
    ContainerCenterLength(Length),

    // Wrapping Row
    IsWrappingRow(bool),
    WrappingVerticalSpacing(f32),
    WrappingSpacingMatchToggle(bool),
    WrappingAlignX(ContainerAlignX),

    // Layout properties
    Spacing(f32),
    AlignItems(Alignment),

    // Text properties
    TextContent(String),
    TextSize(f32),
    Font(FontType),
    TextLineHeight(text::LineHeight),
    TextWrap(TextWrapping),
    TextShaping(TextShaping),
    TextAlignX(AlignText),
    TextAlignY(AlignmentYOption),

    // Button properties
    ButtonPressHandler(OnHandler),

    // TextEditor properties
    TextEditorContent(text_editor::Action),
    TextEditorPlaceholder(String),
    TextEditorSize(f32),
    TextEditorPadding(f32),
    TextEditorFont(FontType),
    TextEditorLineHeight(text::LineHeight),
    TextEditorWrapping(TextWrapping),

    // TextInput properties
    TextInputValue(String),
    TextInputPlaceholder(String),
    IsSecure(bool),
    TextInputOnSubmit(bool),
    TextInputOnPaste(bool),
    TextInputFont(FontType),
    TextInputAlignment(ContainerAlignX),
    TextInputIconEnabled(bool),
    /// Family, upstream name, and codepoint of a picked icon.
    TextInputIconSelected(String, String, u32),
    /// Browses another icon family, keeping the icon if that family has it.
    TextInputIconFamily(String),
    TextInputIconSize(f32),
    TextInputIconSpacing(f32),
    TextInputIconSide(TextInputIconSide),
    TextInputIconPickerFilter(String),

    // Checkbox properties
    CheckboxChecked(bool),
    CheckboxLabel(String),
    CheckboxSize(f32),
    CheckboxSpacing(f32),

    // Radio properties
    RadioSelectedIndex(usize),
    RadioOptions(Vec<String>),
    RadioLabel(String),
    RadioSize(f32),
    RadioSpacing(f32),

    // Slider properties
    SliderValue(f32),
    SliderMin(f32),
    SliderMax(f32),
    SliderStep(f32),
    SliderHeight(f32),
    SliderWidth(f32),

    // Progress properties
    ProgressValue(f32),
    ProgressMin(f32),
    ProgressMax(f32),
    ProgressLength(Length), // main axis (width if horizontal, height if vertical)
    ProgressGirth(f32),     // thickness (height if horizontal, width if vertical)
    ProgressVertical(bool), // orientation

    // Toggler properties
    TogglerActive(bool),
    TogglerLabel(String),
    TogglerSize(f32),
    TogglerSpacing(f32),

    // Collapsible properties
    CollapsibleTitle(String),
    CollapsibleHeaderHeight(f32),
    CollapsibleHeaderClickable(bool),
    CollapsibleExpanded(bool),

    // Generic Overlay properties
    OverlayTitle(String),
    OverlayWidthChoice(OverlayLengthChoice),
    OverlayHeightChoice(OverlayLengthChoice),
    DraftOverlayWidthFixed(String),
    DraftOverlayWidthFillPortion(String),
    DraftOverlayWidthDynamic(String),
    DraftOverlayHeightFixed(String),
    DraftOverlayHeightFillPortion(String),
    DraftOverlayHeightDynamic(String),
    OverlayPadding(f32),
    OverlayRadius(f32),
    OverlayStyle(Option<String>),
    OverlayOnHover(bool),
    OverlayHoverPositionsOnClick(bool),
    OverlayInitiallyOpen(bool),
    OverlayHoverPosition(OverlayPosition),
    OverlayHoverGap(f32),
    OverlayHoverAlignment(ContainerAlignX),
    OverlayHoverMode(OverlayPositionMode),
    OverlayHoverSnap(bool),
    OverlayCloseOnClickOutside(bool),
    OverlayOpaque(bool),
    OverlayOpaqueAlpha(f32),
    OverlayHideHeader(bool),
    OverlayHideCloseButton(bool),
    OverlayBlockDragging(bool),
    OverlayResizable(OverlayResizeMode),
    OverlayResetOnClose(bool),
    OverlayAnimate(bool),
    OverlayAnimationPreset(OverlayAnimationPreset),
    OverlaySafeTriangle(bool),

    /// Applies a named starting point, setting several properties at once.
    ApplyOverlayPreset(OverlayPreset),
    OverlayMinWidth(f32),
    OverlayMaxWidthEnabled(bool),
    OverlayMaxWidth(f32),

    // Menu panel chrome
    MenuSubmenuGap(f32),
    MenuItemPadding(Padding),
    MenuTriggerPadding(Padding),
    MenuPlainTrigger(bool),
    MenuCheckSide(MenuCheckSide),
    MenuGutterSpacing(f32),

    // Menu rows, set on a child of a Menu
    MenuItemKind(MenuItemKind),
    MenuItemChecked(bool),
    MenuItemEnabled(bool),
    MenuItemIconEnabled(bool),
    /// Family, name, codepoint — as the icon picker reports a pick.
    MenuItemIconSelected(String, String, u32),
    MenuItemIconFamily(String),
    MenuItemIconSize(f32),
    MenuItemIconPickerFilter(String),

    // Layer
    LayerAnchor(OverlayAnchor),
    LayerMinHeight(f32),
    LayerStretch(bool),
    LayerPositionEnabled(bool),
    LayerPositionX(f32),
    LayerPositionY(f32),
    LayerDismissOnEscape(bool),

    // Toast stack
    ToastAnchor(OverlayAnchor),
    ToastMargin(f32),
    ToastSpacing(f32),
    ToastWidth(f32),

    // Toast items, set on a child of a Toast
    ToastVariant(ToastVariant),
    ToastWithoutIcon(bool),
    ToastTimeoutSecs(f32),

    // Date picker placement
    DatePickerPositionEnabled(bool),
    DatePickerPositionX(f32),
    DatePickerPositionY(f32),

    // Date Picker properties
    DatePickerSelectionMode(DatePickerSelectionMode),
    DatePickerShowTime(bool),
    DatePickerInitiallyOpen(bool),
    DatePickerInitialSingleDate(String),
    DatePickerInitialRangeStart(String),
    DatePickerInitialRangeEnd(String),
    DatePickerInitialHour(u32),
    DatePickerInitialMinute(u32),

    // Split properties
    SplitAt(f32),
    SplitStrategy(SplitStrategy),
    SplitHandleWidth(f32),

    // Pane grid properties
    PaneLayout(crate::panes::PaneLayout),
    PaneFirstShare(f32),
    PaneResizable(bool),
    PaneDraggable(bool),
    PaneMinSize(f32),
    PaneTitle(String),

    // Rich text properties
    Italic(bool),
    Underline(bool),
    Strikethrough(bool),
    Link(String),

    // Image viewer properties
    ViewerMinScale(f32),
    ViewerMaxScale(f32),
    ViewerScaleStep(f32),
    ViewerPadding(f32),

    // Opaque properties
    OpaqueCaptureScroll(bool),

    // Badge, alert and progress spinner properties
    BadgeSize(MoonSize),
    BadgePill(bool),
    AlertDescription(String),
    AlertDismissible(bool),
    AlertShown(bool),
    SpinnerShape(SpinnerShape),
    SpinnerSize(MoonSize),

    // Drawer and snackbar properties
    DrawerSide(OverlayPosition),
    SnackbarMessages(Vec<String>),
    SnackbarAction(String),
    SnackbarCorner(SnackbarCorner),
    SnackbarWidth(f32),

    // Float properties
    FloatScale(f32),
    FloatTranslateX(f32),
    FloatTranslateY(f32),

    // Responsive properties
    ResponsiveBreakpoint(f32),

    // Sensor properties
    SensorOnShow(bool),
    SensorOnResize(bool),
    SensorOnHide(bool),
    SensorAnticipate(f32),
    SensorDelayMs(u64),

    // PickList properties
    PickListSelected(Option<String>),
    PickListPlaceholder(String),
    PickListOptions(Vec<String>),
    /// The enum its options are.
    PickListEnum(Option<Uuid>),
    /// The struct its options are the rows of.
    PickListLinked(Uuid),
    /// Rust for the list a table shows, and the struct that is in it.
    RowsFrom(String, Uuid),

    // Rule properties
    Orientation(Orientation),
    RuleThickness(f32),

    // Scrollable properties
    ScrollableDirection(iced::widget::scrollable::Direction),
    ScrollableAnchorX(iced::widget::scrollable::Anchor),
    ScrollableAnchorY(iced::widget::scrollable::Anchor),

    // Image
    ImagePath(String),
    ImageFit(ContentFitChoice),
    // Svg
    SvgPath(String),
    SvgFit(ContentFitChoice),
    // Tooltip
    TooltipText(String),
    TooltipPosition(TooltipPosition),

    // ComboBox
    ComboBoxPlaceholder(String),
    ComboBoxSelected(Option<String>),
    ComboBoxState(Vec<String>),
    ComboBoxUseOnInput(bool),
    ComboBoxUseOnOptionHovered(bool),
    ComboBoxUseOnOpen(bool),
    ComboBoxUseOnClose(bool),
    ComboBoxSize(f32),
    ComboBoxEnumId(Option<Uuid>),
    ComboBoxIconEnabled(bool),
    /// Family, upstream name, and codepoint of a picked icon.
    ComboBoxIconSelected(String, String, u32),
    /// Browses another icon family, keeping the icon if that family has it.
    ComboBoxIconFamily(String),
    ComboBoxIconSize(f32),
    ComboBoxIconSpacing(f32),
    ComboBoxIconSide(TextInputIconSide),
    ComboBoxIconPickerFilter(String),

    // Markdown
    MarkdownContent(text_editor::Action),
    MarkdownTextSize(f32),

    // QR Code
    QRCodeData(String),
    QRCodeCellSize(f32),

    // Table
    TableReferencedStruct(Option<Uuid>),
    TablePaddingX(f32),
    TablePaddingY(f32),
    TableSeparatorX(f32),
    TableSeparatorY(f32),
    TableBoldHeaders(bool),

    // DataTable — the whole table
    /// Picking a struct rebuilds the column list from its fields; picking the
    /// same one again leaves the columns alone.
    DataTableStruct(Option<Uuid>),
    DataTableSpacing(f32),
    DataTableOverflowMode(DataTableOverflow),
    DataTableMeasureAll(bool),
    DataTableMeasureSample(f32),
    DataTableMinRowHeight(f32),
    DataTableScrollbarWidth(f32),
    DataTableVerticalScroll(DataTableScrollPolicy),
    DataTableHorizontalScroll(DataTableScrollPolicy),
    DataTableGutter(f32),
    DataTableResizable(bool),
    DataTableMinColumnWidth(f32),
    DataTableRowSelection(DataTableSelection),
    DataTableColumnSelection(DataTableSelection),
    DataTableCellSelection(DataTableSelection),
    DataTableSorting(bool),
    DataTableReorderable(bool),
    DataTableOnCopy(bool),
    DataTableOnRightClick(bool),
    DataTableBoldHeaders(bool),

    // DataTable — one column, by its position in the order
    DataTableColumnHeader(usize, String),
    DataTableColumnSizing(usize, DataTableSizing),
    DataTableColumnWidth(usize, f32),
    DataTableColumnWeight(usize, f32),
    DataTableColumnMinWidth(usize, f32),
    DataTableColumnMaxWidth(usize, f32),
    DataTableColumnAlign(usize, ContainerAlignX),
    DataTableColumnSortable(usize, bool),
    DataTableColumnSticky(usize, bool),
    /// `None` takes the column out of every group.
    DataTableColumnGroup(usize, Option<usize>),
    /// Moves a column one place earlier (`true`) or later (`false`).
    DataTableColumnMoved(usize, bool),

    // DataTable — the header cells spanning those columns
    DataTableGroupAdded,
    DataTableGroupRemoved(usize),
    DataTableGroupHeader(usize, String),
    DataTableGroupSticky(usize, bool),

    // Pin
    PinX(f32),
    PinY(f32),

    // Themer
    ThemerTheme(Option<Theme>),

    // Mouse events
    MouseAreaOnPress(bool),
    MouseAreaOnRelease(bool),
    MouseAreaOnDoubleClick(bool),
    MouseAreaOnRightPress(bool),
    MouseAreaOnRightRelease(bool),
    MouseAreaOnMiddlePress(bool),
    MouseAreaOnMiddleRelease(bool),
    MouseAreaOnScroll(bool),
    MouseAreaOnEnter(bool),
    MouseAreaOnMove(bool),
    MouseAreaOnExit(bool),
    MouseAreaInteraction(Option<MouseInteraction>),

    // View references
    ViewReferenceId(Option<Uuid>, String),
    AddExtraViewRef(Uuid),
    /// Handled by the app, which knows the flows: the pages that the ones in
    /// this widget lead to join them.
    BringPages,
    SetExtraViewRef(usize, Uuid),
    RemoveExtraViewRef(usize),

    // Icon (Lucide) properties
    IconName(String),
    IconCodepoint(u32),
    IconSize(f32),
    /// Family, upstream name, and codepoint of a picked icon.
    IconSelected(String, String, u32),
    /// Browses another icon family, keeping the icon if that family has it.
    IconFamily(String),
    IconPickerFilter(String),
    /// The icon grid scrolled far enough to move its window of results.
    ///
    /// Shared by all three pickers a widget can carry, because only one of
    /// them is open at a time.
    IconPickerWindow(usize),

    // Grid properties
    GridColumns(usize),
    GridSpacing(f32),
    GridFixedWidth(Option<f32>),
    GridUseFluid(bool),
    GridFluidMaxWidth(f32),

    //Do Nothing
    Noop,
}

// Helper function to apply property changes
pub fn apply_property_change(
    properties: &mut Properties,
    change: PropertyChange,
    type_system: &TypeSystem,
) {
    match change {
        PropertyChange::Width(value) => {
            properties.width = value;
            properties.draft_fixed_width.clear();
            properties.draft_fill_portion_width.clear();
        }

        PropertyChange::Height(value) => {
            properties.height = value;
            properties.draft_fixed_height.clear();
            properties.draft_fill_portion_height.clear();
        }
        PropertyChange::AlignItems(value) => properties.align_items = value,

        PropertyChange::MaxWidth(v) => properties.max_width = v,
        PropertyChange::MaxHeight(v) => properties.max_height = v,
        PropertyChange::Clip(v) => properties.clip = v,
        PropertyChange::WidgetId(v) => properties.widget_id = v,
        PropertyChange::CustomStyle(style_name) => properties.custom_style_name = style_name,
        PropertyChange::MenuStyle(style_name) => properties.menu_style_name = style_name,
        PropertyChange::ActiveStyle(v) => properties.active_style_name = v,
        PropertyChange::StyleConditionField(v) => properties.style_condition_field = v,
        PropertyChange::StyleConditionValue(v) => properties.style_condition_value = v,
        PropertyChange::IsWrappingRow(v) => properties.is_wrapping_row = v,
        PropertyChange::WrappingVerticalSpacing(v) => properties.wrapping_vertical_spacing = v,
        PropertyChange::WrappingSpacingMatchToggle(toggle) => {
            properties.match_horizontal_spacing = toggle;
        }
        PropertyChange::WrappingAlignX(v) => properties.wrapping_align_x = v,

        PropertyChange::DraftFixedWidth(text) => {
            properties.draft_fixed_width = text.clone();
            if let Ok(px) = text.trim().parse::<f32>() {
                if px >= 0.0 {
                    properties.width = Length::Fixed(px);
                }
            }
        }
        PropertyChange::DraftFixedHeight(text) => {
            properties.draft_fixed_height = text.clone();
            if let Ok(px) = text.trim().parse::<f32>() {
                if px >= 0.0 {
                    properties.height = Length::Fixed(px);
                }
            }
        }
        PropertyChange::DraftFillPortionWidth(text) => {
            properties.draft_fill_portion_width = text.clone();
            if let Ok(p) = text.trim().parse::<u16>() {
                if p >= 1 {
                    properties.width = Length::FillPortion(p);
                }
            }
        }
        PropertyChange::DraftFillPortionHeight(text) => {
            properties.draft_fill_portion_height = text.clone();
            if let Ok(p) = text.trim().parse::<u16>() {
                if p >= 1 {
                    properties.height = Length::FillPortion(p);
                }
            }
        }
        PropertyChange::DraftTextColor(text) => {
            properties.draft_text_color = text.clone();
            match parse_color_hex(&text) {
                Some(color) => {
                    properties.text_color = color;
                }
                None => {}
            }
        }
        PropertyChange::PaddingMode(mode) => {
            let current = properties.padding;
            properties.padding_mode = mode;

            match mode {
                PaddingMode::Uniform => {
                    properties.padding = Padding::new(current.top);
                }
                PaddingMode::Symmetric => {
                    properties.padding = Padding {
                        top: current.top,
                        right: current.left,
                        bottom: current.top,
                        left: current.left,
                    };
                }
                PaddingMode::Individual => {}
            }
        }

        PropertyChange::PaddingUniform(value) => {
            properties.padding_mode = PaddingMode::Uniform;
            properties.padding = Padding::new(value);
        }

        PropertyChange::PaddingVertical(value) => {
            properties.padding_mode = PaddingMode::Symmetric;
            properties.padding.top = value;
            properties.padding.bottom = value;
        }

        PropertyChange::PaddingHorizontal(value) => {
            properties.padding_mode = PaddingMode::Symmetric;
            properties.padding.left = value;
            properties.padding.right = value;
        }

        PropertyChange::PaddingRight(value) => {
            properties.padding.right = value;
            match properties.padding_mode {
                PaddingMode::Uniform => {
                    properties.padding = Padding::new(value);
                }
                PaddingMode::Symmetric => {
                    properties.padding.left = value;
                }
                PaddingMode::Individual => {}
            }
        }

        PropertyChange::PaddingBottom(value) => {
            properties.padding.bottom = value;
            match properties.padding_mode {
                PaddingMode::Uniform => {
                    properties.padding = Padding::new(value);
                }
                PaddingMode::Symmetric => {
                    properties.padding.top = value;
                }
                PaddingMode::Individual => {}
            }
        }

        PropertyChange::PaddingLeft(value) => {
            properties.padding.left = value;
            match properties.padding_mode {
                PaddingMode::Uniform => {
                    properties.padding = Padding::new(value);
                }
                PaddingMode::Symmetric => {
                    properties.padding.right = value;
                }
                PaddingMode::Individual => {}
            }
        }

        PropertyChange::PaddingTop(value) => {
            properties.padding.top = value;
            match properties.padding_mode {
                PaddingMode::Uniform => {
                    properties.padding = Padding::new(value);
                }
                PaddingMode::Symmetric => {
                    properties.padding.bottom = value;
                }
                PaddingMode::Individual => {}
            }
        }

        PropertyChange::Spacing(value) => properties.spacing = value,

        PropertyChange::WidgetName(value) => properties.widget_name = value,

        PropertyChange::ContainerSizingMode(v) => {
            properties.container_sizing_mode = v;
            // When switching to center modes, copy current width/height as starting point
            match v {
                ContainerSizingMode::CenterX | ContainerSizingMode::Center => {
                    properties.container_center_length = properties.width;
                }
                ContainerSizingMode::CenterY => {
                    properties.container_center_length = properties.height;
                }
                _ => {}
            }
        }
        PropertyChange::ContainerCenterLength(v) => properties.container_center_length = v,
        PropertyChange::AlignX(v) => properties.align_x = v,
        PropertyChange::AlignY(v) => properties.align_y = v,

        PropertyChange::TextContent(value) => properties.text_content = value,
        PropertyChange::TextSize(value) => properties.text_size = value,
        PropertyChange::Font(value) => properties.font = value,
        PropertyChange::TextLineHeight(line_height) => properties.line_height = line_height,
        PropertyChange::TextWrap(wrapping) => properties.wrap = wrapping.to_wrap(),
        PropertyChange::TextShaping(shapping) => properties.shaping = shapping.to_shaping(),
        PropertyChange::TextAlignX(alignment) => {
            properties.text_align_x = alignment.to_alignment().into()
        }
        PropertyChange::TextAlignY(alignment) => properties.text_align_y = alignment.to_alignment(),

        PropertyChange::ButtonPressHandler(handler) => {
            // Reset all to false first
            properties.button_on_press_enabled = false;
            properties.button_on_press_with_enabled = false;
            properties.button_on_press_maybe_enabled = false;

            // Set the selected one
            match handler {
                OnHandler::None => {} // All stay false
                OnHandler::OnAction => properties.button_on_press_enabled = true,
                OnHandler::OnActionWith => properties.button_on_press_with_enabled = true,
                OnHandler::OnActionMaybe => properties.button_on_press_maybe_enabled = true,
            }
        }

        // TextEditor properties
        PropertyChange::TextEditorContent(action) => {
            properties.text_editor_content.perform(action);
        }
        PropertyChange::TextEditorPlaceholder(value) => properties.text_editor_placeholder = value,
        PropertyChange::TextEditorSize(value) => properties.text_editor_size = value,
        PropertyChange::TextEditorPadding(value) => properties.text_editor_padding = value,
        PropertyChange::TextEditorFont(font) => properties.text_editor_font = font,
        PropertyChange::TextEditorLineHeight(line_height) => {
            properties.text_editor_line_height = line_height
        }
        PropertyChange::TextEditorWrapping(wrapping) => {
            properties.text_editor_wrapping = wrapping.to_wrap()
        }

        // TextInput properties
        PropertyChange::TextInputValue(value) => properties.text_input_value = value,
        PropertyChange::TextInputPlaceholder(value) => properties.text_input_placeholder = value,
        PropertyChange::IsSecure(value) => properties.is_secure = value,
        PropertyChange::TextInputOnSubmit(b) => properties.text_input_on_submit = b,
        PropertyChange::TextInputOnPaste(b) => properties.text_input_on_paste = b,
        PropertyChange::TextInputFont(font) => properties.text_input_font = font,
        PropertyChange::TextInputAlignment(align_x) => properties.text_input_alignment = align_x,
        PropertyChange::TextInputIconEnabled(v) => properties.text_input_icon_enabled = v,
        PropertyChange::TextInputIconSelected(family, name, cp) => {
            properties.text_input_icon_family = family;
            properties.text_input_icon_name = name;
            properties.text_input_icon_codepoint = cp;
        }
        PropertyChange::TextInputIconFamily(family) => {
            let (name, cp) = crate::icon::retarget(&family, &properties.text_input_icon_name);

            properties.text_input_icon_family = family;
            properties.text_input_icon_name = name;
            properties.icon_picker_window = 0;
            properties.text_input_icon_codepoint = cp;
        }
        PropertyChange::TextInputIconSize(v) => properties.text_input_icon_size = v,
        PropertyChange::TextInputIconSpacing(v) => properties.text_input_icon_spacing = v,
        PropertyChange::TextInputIconSide(v) => properties.text_input_icon_side = v,
        PropertyChange::TextInputIconPickerFilter(v) => {
            properties.text_input_icon_picker_filter = v;
            properties.icon_picker_window = 0;
        }

        // Checkbox properties
        PropertyChange::CheckboxChecked(value) => properties.checkbox_checked = value,
        PropertyChange::CheckboxLabel(value) => properties.checkbox_label = value,
        PropertyChange::CheckboxSize(value) => properties.checkbox_size = value,
        PropertyChange::CheckboxSpacing(value) => properties.checkbox_spacing = value,

        // Slider properties
        PropertyChange::SliderValue(value) => properties.slider_value = value,
        PropertyChange::SliderMin(value) => properties.slider_min = value,
        PropertyChange::SliderMax(value) => properties.slider_max = value,
        PropertyChange::SliderStep(value) => properties.slider_step = value,
        PropertyChange::SliderHeight(value) => properties.slider_height = value,
        PropertyChange::SliderWidth(value) => properties.slider_width = value,

        // Radio properties
        PropertyChange::RadioSelectedIndex(value) => {
            if value < properties.radio_options.len() {
                properties.radio_selected_index = value;
            }
        }
        PropertyChange::RadioOptions(value) => {
            properties.radio_options = value;
            // Reset selection if it's out of bounds
            if properties.radio_selected_index >= properties.radio_options.len() {
                properties.radio_selected_index = 0;
            }
        }
        PropertyChange::RadioLabel(value) => properties.radio_label = value,
        PropertyChange::RadioSize(value) => properties.radio_size = value,
        PropertyChange::RadioSpacing(value) => properties.radio_spacing = value,

        // Progress properties
        PropertyChange::ProgressValue(v) => {
            let lo = properties.progress_min.min(properties.progress_max);
            let hi = properties.progress_min.max(properties.progress_max);
            properties.progress_value = v.clamp(lo, hi);
        }
        PropertyChange::ProgressMin(v) => {
            properties.progress_min = v;
            let lo = properties.progress_min.min(properties.progress_max);
            let hi = properties.progress_min.max(properties.progress_max);
            properties.progress_value = properties.progress_value.clamp(lo, hi);
        }
        PropertyChange::ProgressMax(v) => {
            properties.progress_max = v;
            let lo = properties.progress_min.min(properties.progress_max);
            let hi = properties.progress_min.max(properties.progress_max);
            properties.progress_value = properties.progress_value.clamp(lo, hi);
        }
        PropertyChange::ProgressLength(len) => properties.progress_length = len,
        PropertyChange::ProgressGirth(len) => properties.progress_girth = len,
        PropertyChange::ProgressVertical(v) => properties.progress_vertical = v,

        // Toggler properties
        PropertyChange::TogglerActive(value) => properties.toggler_active = value,
        PropertyChange::TogglerLabel(value) => properties.toggler_label = value,
        PropertyChange::TogglerSize(value) => properties.toggler_size = value,
        PropertyChange::TogglerSpacing(value) => properties.toggler_spacing = value,

        // Collapsible properties
        PropertyChange::CollapsibleTitle(value) => properties.collapsible_title = value,
        PropertyChange::CollapsibleHeaderHeight(value) => {
            properties.collapsible_header_height = value.max(0.0)
        }
        PropertyChange::CollapsibleHeaderClickable(value) => {
            properties.collapsible_header_clickable = value
        }
        PropertyChange::CollapsibleExpanded(value) => properties.collapsible_expanded = value,

        // Generic Overlay properties
        PropertyChange::OverlayTitle(value) => properties.overlay_title = value,
        PropertyChange::OverlayWidthChoice(choice) => match choice {
            OverlayLengthChoice::Fill => {
                properties.overlay_width_dynamic = false;
                properties.overlay_width = Length::Fill;
            }
            OverlayLengthChoice::FillPortion => {
                properties.overlay_width_dynamic = false;
                if !matches!(
                    properties.overlay_width,
                    Length::FillPortion(_)
                ) {
                    properties.overlay_width = Length::FillPortion(1);
                }
            }
            OverlayLengthChoice::Shrink => {
                properties.overlay_width_dynamic = false;
                properties.overlay_width = Length::Shrink;
            }
            OverlayLengthChoice::Fixed => {
                properties.overlay_width_dynamic = false;
                if !matches!(properties.overlay_width, Length::Fixed(_)) {
                    properties.overlay_width = Length::Fixed(120.0);
                }
            }
            OverlayLengthChoice::Dynamic => {
                properties.overlay_width_dynamic = true;
                if properties.overlay_width_dynamic_factor <= 0.0 {
                    properties.overlay_width_dynamic_factor = 1.0;
                }
            }
        },
        PropertyChange::OverlayHeightChoice(choice) => match choice {
            OverlayLengthChoice::Fill => {
                properties.overlay_height_dynamic = false;
                properties.overlay_height = Length::Fill;
            }
            OverlayLengthChoice::FillPortion => {
                properties.overlay_height_dynamic = false;
                if !matches!(
                    properties.overlay_height,
                    Length::FillPortion(_)
                ) {
                    properties.overlay_height = Length::FillPortion(1);
                }
            }
            OverlayLengthChoice::Shrink => {
                properties.overlay_height_dynamic = false;
                properties.overlay_height = Length::Shrink;
            }
            OverlayLengthChoice::Fixed => {
                properties.overlay_height_dynamic = false;
                if !matches!(properties.overlay_height, Length::Fixed(_)) {
                    properties.overlay_height = Length::Fixed(120.0);
                }
            }
            OverlayLengthChoice::Dynamic => {
                properties.overlay_height_dynamic = true;
                if properties.overlay_height_dynamic_factor <= 0.0 {
                    properties.overlay_height_dynamic_factor = 1.0;
                }
            }
        },
        PropertyChange::DraftOverlayWidthFixed(text) => {
            properties.draft_overlay_width_fixed = text.clone();
            if let Ok(px) = text.trim().parse::<f32>() {
                if px >= 0.0 {
                    properties.overlay_width = Length::Fixed(px);
                }
            }
        }
        PropertyChange::DraftOverlayWidthFillPortion(text) => {
            properties.draft_overlay_width_fill_portion = text.clone();
            if let Ok(portion) = text.trim().parse::<u16>() {
                if portion >= 1 {
                    properties.overlay_width = Length::FillPortion(portion);
                }
            }
        }
        PropertyChange::DraftOverlayWidthDynamic(text) => {
            properties.draft_overlay_width_dynamic = text.clone();
            if let Ok(factor) = text.trim().parse::<f32>() {
                if factor > 0.0 {
                    properties.overlay_width_dynamic_factor = factor;
                }
            }
        }
        PropertyChange::DraftOverlayHeightFixed(text) => {
            properties.draft_overlay_height_fixed = text.clone();
            if let Ok(px) = text.trim().parse::<f32>() {
                if px >= 0.0 {
                    properties.overlay_height = Length::Fixed(px);
                }
            }
        }
        PropertyChange::DraftOverlayHeightFillPortion(text) => {
            properties.draft_overlay_height_fill_portion = text.clone();
            if let Ok(portion) = text.trim().parse::<u16>() {
                if portion >= 1 {
                    properties.overlay_height = Length::FillPortion(portion);
                }
            }
        }
        PropertyChange::DraftOverlayHeightDynamic(text) => {
            properties.draft_overlay_height_dynamic = text.clone();
            if let Ok(factor) = text.trim().parse::<f32>() {
                if factor > 0.0 {
                    properties.overlay_height_dynamic_factor = factor;
                }
            }
        }
        PropertyChange::OverlayPadding(value) => {
            properties.overlay_padding = value.max(0.0)
        }
        PropertyChange::OverlayRadius(value) => {
            properties.overlay_radius = value.max(0.0)
        }
        PropertyChange::OverlayStyle(value) => {
            properties.overlay_style_name = value
        }
        PropertyChange::OverlayOnHover(value) => properties.overlay_on_hover = value,
        PropertyChange::OverlayHoverPositionsOnClick(value) => {
            properties.overlay_hover_positions_on_click = value
        }
        PropertyChange::OverlayInitiallyOpen(value) => {
            properties.overlay_initially_open = value
        }
        PropertyChange::OverlayHoverPosition(value) => {
            properties.overlay_hover_position = value
        }
        PropertyChange::OverlayHoverGap(value) => {
            properties.overlay_hover_gap = value.max(0.0)
        }
        PropertyChange::OverlayHoverAlignment(value) => {
            properties.overlay_hover_alignment = value
        }
        PropertyChange::OverlayHoverMode(value) => {
            properties.overlay_hover_mode = value
        }
        PropertyChange::OverlayHoverSnap(value) => {
            properties.overlay_hover_snap = value
        }
        PropertyChange::OverlayCloseOnClickOutside(value) => {
            properties.overlay_close_on_click_outside = value
        }
        PropertyChange::OverlayOpaque(value) => properties.overlay_opaque = value,
        PropertyChange::OverlayOpaqueAlpha(value) => {
            properties.overlay_opaque_alpha = value.clamp(0.1, 1.0)
        }
        PropertyChange::OverlayHideHeader(value) => {
            properties.overlay_hide_header = value
        }
        PropertyChange::OverlayHideCloseButton(value) => {
            properties.overlay_hide_close_button = value
        }
        PropertyChange::OverlayBlockDragging(value) => {
            properties.overlay_block_dragging = value
        }
        PropertyChange::OverlayResizable(value) => {
            properties.overlay_resizable = value
        }
        PropertyChange::OverlayResetOnClose(value) => {
            properties.overlay_reset_on_close = value
        }
        PropertyChange::OverlayAnimate(value) => properties.overlay_animate = value,
        PropertyChange::OverlayAnimationPreset(value) => {
            properties.overlay_animation_preset = value
        }
        PropertyChange::OverlaySafeTriangle(value) => {
            properties.overlay_safe_triangle = value
        }
        PropertyChange::ApplyOverlayPreset(preset) => {
            // Mirrors the widgets crate's own constructors. `layer()` is the
            // baseline every Layer preset starts from, so each arm states the
            // whole shape rather than only its difference — picking a preset
            // twice, or moving between them, then lands somewhere predictable.
            match preset {
                OverlayPreset::LayerPlain
                | OverlayPreset::LayerDialog
                | OverlayPreset::LayerModal
                | OverlayPreset::LayerSheet => {
                    properties.layer_anchor = OverlayAnchor::Center;
                    properties.overlay_hover_gap = 16.0;
                    properties.overlay_padding = 16.0;
                    properties.overlay_radius = 10.0;
                    properties.layer_stretch = false;
                    properties.overlay_opaque = false;
                    properties.overlay_opaque_alpha = 0.4;
                    properties.overlay_hide_header = true;
                    properties.overlay_hide_close_button = false;
                    properties.overlay_block_dragging = true;
                    properties.overlay_resizable = OverlayResizeMode::None;

                    match preset {
                        OverlayPreset::LayerDialog => {
                            properties.overlay_opaque = true;
                        }
                        OverlayPreset::LayerModal => {
                            properties.overlay_opaque = true;
                            properties.overlay_hide_header = false;
                            properties.overlay_block_dragging = false;
                            properties.overlay_resizable = OverlayResizeMode::Always;
                        }
                        OverlayPreset::LayerSheet => {
                            properties.overlay_opaque = true;
                            properties.layer_anchor = OverlayAnchor::Right;
                            properties.overlay_hover_gap = 0.0;
                            properties.overlay_radius = 0.0;
                            properties.layer_stretch = true;
                        }
                        _ => {}
                    }
                }
                OverlayPreset::PopoverPress => properties.overlay_on_hover = false,
                OverlayPreset::PopoverHover => properties.overlay_on_hover = true,
            }
        }
        PropertyChange::OverlayMinWidth(value) => properties.overlay_min_width = value,
        PropertyChange::OverlayMaxWidthEnabled(value) => {
            // Keep whatever bound was last typed when the checkbox goes back on.
            properties.overlay_max_width = value.then(|| {
                properties
                    .overlay_max_width
                    .unwrap_or(DEFAULT_OVERLAY_MAX_WIDTH)
            })
        }
        PropertyChange::OverlayMaxWidth(value) => properties.overlay_max_width = Some(value),

        PropertyChange::MenuSubmenuGap(value) => properties.menu_submenu_gap = value,
        PropertyChange::MenuItemPadding(value) => properties.menu_item_padding = value,
        PropertyChange::MenuTriggerPadding(value) => properties.menu_trigger_padding = value,
        PropertyChange::MenuPlainTrigger(value) => properties.menu_plain_trigger = value,
        PropertyChange::MenuCheckSide(value) => properties.menu_check_side = value,
        PropertyChange::MenuGutterSpacing(value) => properties.menu_gutter_spacing = value,

        PropertyChange::MenuItemKind(value) => properties.menu_item_kind = value,
        PropertyChange::MenuItemChecked(value) => properties.menu_item_checked = value,
        PropertyChange::MenuItemEnabled(value) => properties.menu_item_enabled = value,
        PropertyChange::MenuItemIconEnabled(value) => properties.menu_item_icon_enabled = value,
        PropertyChange::MenuItemIconSelected(family, name, _) => {
            properties.menu_item_icon_family = family;
            properties.menu_item_icon_name = name;
        }
        PropertyChange::MenuItemIconFamily(family) => {
            // Names collide across families, so the same icon has to be looked
            // up again under the new one.
            let (name, _) = crate::icon::retarget(&family, &properties.menu_item_icon_name);

            properties.menu_item_icon_family = family;
            properties.menu_item_icon_name = name;
            properties.icon_picker_window = 0;
        }
        PropertyChange::MenuItemIconSize(value) => properties.menu_item_icon_size = value,
        PropertyChange::MenuItemIconPickerFilter(value) => {
            properties.menu_item_icon_picker_filter = value;
            properties.icon_picker_window = 0;
        }

        PropertyChange::LayerAnchor(value) => properties.layer_anchor = value,
        PropertyChange::LayerMinHeight(value) => properties.layer_min_height = value,
        PropertyChange::LayerStretch(value) => properties.layer_stretch = value,
        PropertyChange::LayerPositionEnabled(value) => properties.layer_position_enabled = value,
        PropertyChange::LayerPositionX(value) => properties.layer_position_x = value,
        PropertyChange::LayerPositionY(value) => properties.layer_position_y = value,
        PropertyChange::LayerDismissOnEscape(value) => properties.layer_dismiss_on_escape = value,

        PropertyChange::ToastAnchor(value) => properties.toast_anchor = value,
        PropertyChange::ToastMargin(value) => properties.toast_margin = value,
        PropertyChange::ToastSpacing(value) => properties.toast_spacing = value,
        PropertyChange::ToastWidth(value) => properties.toast_width = value,

        PropertyChange::ToastVariant(value) => properties.toast_variant = value,
        PropertyChange::ToastWithoutIcon(value) => properties.toast_without_icon = value,
        PropertyChange::ToastTimeoutSecs(value) => properties.toast_timeout_secs = value,

        PropertyChange::DatePickerPositionEnabled(value) => {
            properties.date_picker_position_enabled = value
        }
        PropertyChange::DatePickerPositionX(value) => properties.date_picker_position_x = value,
        PropertyChange::DatePickerPositionY(value) => properties.date_picker_position_y = value,

        // Date Picker properties
        PropertyChange::DatePickerSelectionMode(value) => properties.date_picker_mode = value,
        PropertyChange::DatePickerShowTime(value) => properties.date_picker_show_time = value,
        PropertyChange::DatePickerInitiallyOpen(value) => {
            properties.date_picker_initially_open = value
        }
        PropertyChange::DatePickerInitialSingleDate(value) => {
            properties.date_picker_initial_single_date = value
        }
        PropertyChange::DatePickerInitialRangeStart(value) => {
            properties.date_picker_initial_range_start = value
        }
        PropertyChange::DatePickerInitialRangeEnd(value) => {
            properties.date_picker_initial_range_end = value
        }
        PropertyChange::DatePickerInitialHour(value) => {
            properties.date_picker_initial_hour = value.min(23)
        }
        PropertyChange::DatePickerInitialMinute(value) => {
            properties.date_picker_initial_minute = value.min(59)
        }

        // Split properties
        PropertyChange::SplitAt(value) => match properties.split_strategy {
            SplitStrategy::Relative => properties.split_at = value.clamp(0.0, 1.0),
            SplitStrategy::Start | SplitStrategy::End => properties.split_at = value.max(0.0),
        },
        PropertyChange::SplitStrategy(value) => {
            properties.split_strategy = value;
            match value {
                SplitStrategy::Relative => {
                    if !(0.0..=1.0).contains(&properties.split_at) {
                        properties.split_at = 0.5;
                    }
                }
                SplitStrategy::Start | SplitStrategy::End => {
                    if properties.split_at <= 1.0 {
                        properties.split_at = 240.0;
                    }
                }
            }
        }
        PropertyChange::SplitHandleWidth(value) => {
            properties.split_handle_width = value.clamp(1.0, 64.0)
        }

        // Pane grid properties
        PropertyChange::PaneLayout(value) => properties.pane_layout = value,
        PropertyChange::PaneFirstShare(value) => properties.pane_first_share = value,
        PropertyChange::PaneResizable(value) => properties.pane_resizable = value,
        PropertyChange::PaneDraggable(value) => properties.pane_draggable = value,
        PropertyChange::PaneMinSize(value) => properties.pane_min_size = value,
        PropertyChange::PaneTitle(value) => properties.pane_title = value,

        PropertyChange::Italic(value) => properties.italic = value,
        PropertyChange::Underline(value) => properties.underline = value,
        PropertyChange::Strikethrough(value) => properties.strikethrough = value,
        PropertyChange::Link(value) => properties.link = value,
        PropertyChange::ViewerMinScale(value) => properties.viewer_min_scale = value,
        PropertyChange::ViewerMaxScale(value) => properties.viewer_max_scale = value,
        PropertyChange::ViewerScaleStep(value) => properties.viewer_scale_step = value,
        PropertyChange::ViewerPadding(value) => properties.viewer_padding = value,
        PropertyChange::OpaqueCaptureScroll(value) => properties.opaque_capture_scroll = value,
        PropertyChange::BadgeSize(value) => properties.badge_size = value,
        PropertyChange::BadgePill(value) => properties.badge_pill = value,
        PropertyChange::AlertDescription(value) => properties.alert_description = value,
        PropertyChange::AlertDismissible(value) => properties.alert_dismissible = value,
        PropertyChange::AlertShown(value) => properties.alert_shown = value,
        PropertyChange::SpinnerShape(value) => properties.spinner_shape = value,
        PropertyChange::SpinnerSize(value) => properties.spinner_size = value,
        PropertyChange::DrawerSide(value) => properties.drawer_side = value,
        PropertyChange::SnackbarMessages(value) => properties.snackbar_messages = value,
        PropertyChange::SnackbarAction(value) => properties.snackbar_action = value,
        PropertyChange::SnackbarCorner(value) => properties.snackbar_corner = value,
        PropertyChange::SnackbarWidth(value) => properties.snackbar_width = value,

        // Float properties
        PropertyChange::FloatScale(value) => properties.float_scale = value.max(0.1),
        PropertyChange::FloatTranslateX(value) => properties.float_translate_x = value,
        PropertyChange::FloatTranslateY(value) => properties.float_translate_y = value,

        // Responsive properties
        PropertyChange::ResponsiveBreakpoint(value) => {
            properties.responsive_breakpoint = value.max(0.0)
        }

        // Sensor properties
        PropertyChange::SensorOnShow(value) => properties.sensor_on_show = value,
        PropertyChange::SensorOnResize(value) => properties.sensor_on_resize = value,
        PropertyChange::SensorOnHide(value) => properties.sensor_on_hide = value,
        PropertyChange::SensorAnticipate(value) => properties.sensor_anticipate = value.max(0.0),
        PropertyChange::SensorDelayMs(value) => properties.sensor_delay_ms = value,

        // PickList properties
        PropertyChange::PickListSelected(value) => properties.picklist_selected = value,
        PropertyChange::PickListPlaceholder(value) => properties.picklist_placeholder = value,
        PropertyChange::PickListOptions(value) => properties.picklist_options = value,
        PropertyChange::PickListEnum(id) => {
            properties.referenced_enum = id;
            properties.picklist_linked = None;
            properties.picklist_selected = None;
        }
        PropertyChange::PickListLinked(id) => {
            properties.referenced_enum = None;
            properties.picklist_linked = Some(id);
            properties.picklist_selected = None;
        }
        PropertyChange::RowsFrom(code, item) => {
            let columns = PropertyChange::DataTableStruct(Some(item));
            apply_property_change(properties, columns, type_system);
            properties.table_referenced_struct = Some(item);
            properties.rows_from = code;
        }

        // Rule properties
        PropertyChange::RuleThickness(v) => properties.rule_thickness = v,

        //Rule + Space properties
        PropertyChange::Orientation(v) => properties.orientation = v,

        // Scrollable properties
        PropertyChange::ScrollableDirection(value) => properties.scroll_dir = value,
        PropertyChange::ScrollableAnchorX(value) => properties.anchor_x = value,
        PropertyChange::ScrollableAnchorY(value) => properties.anchor_y = value,

        // Image properties
        PropertyChange::ImagePath(v) => properties.image_path = v,
        PropertyChange::ImageFit(v) => properties.image_fit = v,

        // Svg properties
        PropertyChange::SvgPath(v) => properties.svg_path = v,
        PropertyChange::SvgFit(v) => properties.svg_fit = v,

        // Tooltip properties
        PropertyChange::TooltipText(v) => properties.tooltip_text = v,
        PropertyChange::TooltipPosition(v) => properties.tooltip_position = v,

        PropertyChange::ComboBoxSelected(v) => properties.combobox_selected = v,
        PropertyChange::ComboBoxPlaceholder(v) => properties.combobox_placeholder = v,
        PropertyChange::ComboBoxState(v) => {
            properties.combobox_options = v.clone();
            // Recreate state with new options
            properties.combobox_state = combo_box::State::new(v);
        }
        PropertyChange::ComboBoxUseOnInput(v) => properties.combobox_use_on_input = v,
        PropertyChange::ComboBoxUseOnOptionHovered(v) => {
            properties.combobox_use_on_option_hovered = v
        }
        PropertyChange::ComboBoxUseOnOpen(v) => properties.combobox_use_on_open = v,
        PropertyChange::ComboBoxUseOnClose(v) => properties.combobox_use_on_close = v,
        PropertyChange::ComboBoxSize(v) => properties.combobox_size = v,
        PropertyChange::ComboBoxIconEnabled(v) => properties.combobox_icon_enabled = v,
        PropertyChange::ComboBoxIconSelected(family, name, cp) => {
            properties.combobox_icon_family = family;
            properties.combobox_icon_name = name;
            properties.combobox_icon_codepoint = cp;
        }
        PropertyChange::ComboBoxIconFamily(family) => {
            let (name, cp) = crate::icon::retarget(&family, &properties.combobox_icon_name);

            properties.combobox_icon_family = family;
            properties.combobox_icon_name = name;
            properties.icon_picker_window = 0;
            properties.combobox_icon_codepoint = cp;
        }
        PropertyChange::ComboBoxIconSize(v) => properties.combobox_icon_size = v,
        PropertyChange::ComboBoxIconSpacing(v) => properties.combobox_icon_spacing = v,
        PropertyChange::ComboBoxIconSide(v) => properties.combobox_icon_side = v,
        PropertyChange::ComboBoxIconPickerFilter(v) => {
            properties.combobox_icon_picker_filter = v;
            properties.icon_picker_window = 0;
        }
        PropertyChange::ComboBoxEnumId(id) => {
            //Set referenced_enum Id
            properties.referenced_enum = id;

            //Update combo_box state from Enum
            let state = if let Some(ref enum_id) = properties.referenced_enum {
                if let Some(enum_def) = type_system.get_enum(enum_id.clone()) {
                    let variants: Vec<String> =
                        enum_def.variants.iter().map(|v| v.name.clone()).collect();

                    combo_box::State::new(variants)
                } else {
                    combo_box::State::new(vec![])
                }
            } else {
                combo_box::State::new(vec![])
            };

            properties.combobox_state = state;
        }

        PropertyChange::MarkdownContent(action) => {
            let is_edit = action.is_edit();

            properties.markdown_source.perform(action);

            if is_edit {
                properties.markdown_content =
                    markdown::Content::parse(&properties.markdown_source.text())
                        .items()
                        .to_vec();
            }
        }
        PropertyChange::MarkdownTextSize(v) => properties.markdown_text_size = v,

        PropertyChange::QRCodeData(url) => {
            properties.qrcode_link = url;
            properties.qrcode_data = qr_code::Data::new(&properties.qrcode_link).ok();
        }
        PropertyChange::QRCodeCellSize(v) => properties.qrcode_cell_size = v,

        PropertyChange::TableReferencedStruct(v) => {
            properties.table_referenced_struct = v;
            properties.rows_from.clear();
        }
        PropertyChange::TablePaddingX(v) => properties.table_padding_x = v,
        PropertyChange::TablePaddingY(v) => properties.table_padding_y = v,
        PropertyChange::TableSeparatorX(v) => properties.table_separator_x = v,
        PropertyChange::TableSeparatorY(v) => properties.table_separator_y = v,
        PropertyChange::TableBoldHeaders(v) => properties.table_bold_headers = v,

        PropertyChange::DataTableStruct(v) => {
            properties.data_table_referenced_struct = v;
            properties.rows_from.clear();

            // The struct's fields *are* the columns, so picking one rebuilds
            // the list. Columns for a field that is still there keep their
            // settings.
            let fields: Vec<String> = v
                .and_then(|id| type_system.get_struct(id))
                .map(|def| def.fields.iter().map(|field| field.name.clone()).collect())
                .unwrap_or_default();

            properties.sync_data_table_columns(&fields);
        }
        PropertyChange::DataTableSpacing(v) => properties.data_table_spacing = v,
        PropertyChange::DataTableOverflowMode(v) => properties.data_table_overflow = v,
        PropertyChange::DataTableMeasureAll(v) => properties.data_table_measure_all = v,
        PropertyChange::DataTableMeasureSample(v) => properties.data_table_measure_sample = v,
        PropertyChange::DataTableMinRowHeight(v) => properties.data_table_min_row_height = v,
        PropertyChange::DataTableScrollbarWidth(v) => properties.data_table_scrollbar_width = v,
        PropertyChange::DataTableVerticalScroll(v) => properties.data_table_vertical_scroll = v,
        PropertyChange::DataTableHorizontalScroll(v) => {
            properties.data_table_horizontal_scroll = v
        }
        PropertyChange::DataTableGutter(v) => properties.data_table_gutter = v,
        PropertyChange::DataTableResizable(v) => properties.data_table_resizable = v,
        PropertyChange::DataTableMinColumnWidth(v) => properties.data_table_min_column_width = v,
        PropertyChange::DataTableRowSelection(v) => properties.data_table_row_selection = v,
        PropertyChange::DataTableColumnSelection(v) => properties.data_table_column_selection = v,
        PropertyChange::DataTableCellSelection(v) => properties.data_table_cell_selection = v,
        PropertyChange::DataTableSorting(v) => properties.data_table_sorting = v,
        PropertyChange::DataTableReorderable(v) => properties.data_table_reorderable = v,
        PropertyChange::DataTableOnCopy(v) => properties.data_table_on_copy = v,
        PropertyChange::DataTableOnRightClick(v) => properties.data_table_on_right_click = v,
        PropertyChange::DataTableBoldHeaders(v) => properties.data_table_bold_headers = v,

        PropertyChange::DataTableColumnHeader(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                column.header = v;
            }
        }
        PropertyChange::DataTableColumnSizing(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                column.sizing = v;
            }
        }
        PropertyChange::DataTableColumnWidth(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                column.width = v;
            }
        }
        PropertyChange::DataTableColumnWeight(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                // A weight of zero would take no share at all, which is what
                // `Fit` already means.
                column.weight = (v.round().max(1.0)) as u16;
            }
        }
        PropertyChange::DataTableColumnMinWidth(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                column.min_width = v;
            }
        }
        PropertyChange::DataTableColumnMaxWidth(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                column.max_width = v;
            }
        }
        PropertyChange::DataTableColumnAlign(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                column.align = v;
            }
        }
        PropertyChange::DataTableColumnSortable(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                column.sortable = v;
            }
        }
        PropertyChange::DataTableColumnSticky(index, v) => {
            if let Some(column) = properties.data_table_columns.get_mut(index) {
                column.sticky = v;
            }
        }
        PropertyChange::DataTableColumnGroup(index, group) => {
            properties.assign_data_table_group(index, group);
        }
        PropertyChange::DataTableColumnMoved(index, earlier) => {
            properties.move_data_table_column(index, earlier);
        }

        PropertyChange::DataTableGroupAdded => {
            properties
                .data_table_groups
                .push(crate::data_structures::types::type_implementations::DataTableGroup {
                    header: format!("Group {}", properties.data_table_groups.len() + 1),
                    sticky: false,
                });
        }
        PropertyChange::DataTableGroupRemoved(index) => {
            properties.remove_data_table_group(index);
        }
        PropertyChange::DataTableGroupHeader(index, v) => {
            if let Some(group) = properties.data_table_groups.get_mut(index) {
                group.header = v;
            }
        }
        PropertyChange::DataTableGroupSticky(index, v) => {
            if let Some(group) = properties.data_table_groups.get_mut(index) {
                group.sticky = v;
            }
        }

        PropertyChange::PinX(v) => properties.pin_point.x = v,
        PropertyChange::PinY(v) => properties.pin_point.y = v,

        PropertyChange::ThemerTheme(v) => properties.themer_theme = v,

        PropertyChange::Noop => {}

        PropertyChange::MouseAreaOnPress(b) => properties.mousearea_on_press = b,
        PropertyChange::MouseAreaOnRelease(b) => properties.mousearea_on_release = b,
        PropertyChange::MouseAreaOnDoubleClick(b) => properties.mousearea_on_double_click = b,
        PropertyChange::MouseAreaOnRightPress(b) => properties.mousearea_on_right_press = b,
        PropertyChange::MouseAreaOnRightRelease(b) => properties.mousearea_on_right_release = b,
        PropertyChange::MouseAreaOnMiddlePress(b) => properties.mousearea_on_middle_press = b,
        PropertyChange::MouseAreaOnMiddleRelease(b) => properties.mousearea_on_middle_release = b,
        PropertyChange::MouseAreaOnScroll(b) => properties.mousearea_on_scroll = b,
        PropertyChange::MouseAreaOnEnter(b) => properties.mousearea_on_enter = b,
        PropertyChange::MouseAreaOnMove(b) => properties.mousearea_on_move = b,
        PropertyChange::MouseAreaOnExit(b) => properties.mousearea_on_exit = b,
        PropertyChange::MouseAreaInteraction(interaction) => {
            properties.mousearea_interaction = interaction
        }

        PropertyChange::ViewReferenceId(view_id, name) => {
            properties.referenced_view_id = view_id;
            properties.widget_name = name;
        }
        PropertyChange::BringPages => {}
        PropertyChange::AddExtraViewRef(view_id) => properties.extra_view_ids.push(view_id),
        PropertyChange::SetExtraViewRef(idx, view_id) => {
            if let Some(slot) = properties.extra_view_ids.get_mut(idx) {
                *slot = view_id;
            }
        }
        PropertyChange::RemoveExtraViewRef(idx) => {
            if idx < properties.extra_view_ids.len() {
                properties.extra_view_ids.remove(idx);
            }
        }

        // Icon properties
        PropertyChange::IconName(v) => properties.icon_name = v,
        PropertyChange::IconCodepoint(v) => properties.icon_codepoint = v,
        PropertyChange::IconSize(v) => properties.icon_size = v,
        PropertyChange::IconSelected(family, name, codepoint) => {
            properties.icon_family = family;
            properties.icon_name = name;
            properties.icon_codepoint = codepoint;
            properties.icon_picker_window = 0;
        }
        PropertyChange::IconFamily(family) => {
            let (name, codepoint) = crate::icon::retarget(&family, &properties.icon_name);

            properties.icon_family = family;
            properties.icon_name = name;
            properties.icon_codepoint = codepoint;
        }
        PropertyChange::IconPickerFilter(v) => {
            properties.icon_picker_filter = v;
            // A different search is a different result set, so the window
            // starts again from the top.
            properties.icon_picker_window = 0;
        }
        PropertyChange::IconPickerWindow(start) => properties.icon_picker_window = start,

        // Grid properties
        PropertyChange::GridColumns(v) => properties.grid_columns = v,
        PropertyChange::GridSpacing(v) => properties.grid_spacing = v,
        PropertyChange::GridFixedWidth(v) => properties.grid_fixed_width = v,
        PropertyChange::GridUseFluid(v) => properties.grid_use_fluid = v,
        PropertyChange::GridFluidMaxWidth(v) => properties.grid_fluid_max_width = v,

        // Action system
    }
}

fn parse_color_hex(s: &str) -> Option<iced::Color> {
    let t = s.trim().trim_start_matches('#');
    let hex = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
    match t.len() {
        6 => {
            if let (Some(r), Some(g), Some(b)) = (hex(0), hex(2), hex(4)) {
                return Some(Color::from_rgba8(r, g, b, 255.0));
            } else {
                None
            }
        }
        8 => {
            if let (Some(r), Some(g), Some(b), Some(a)) = (hex(0), hex(2), hex(4), hex(6)) {
                return Some(Color::from_rgba8(r, g, b, a.into()));
            } else {
                None
            }
        }
        _ => None,
    }
}
