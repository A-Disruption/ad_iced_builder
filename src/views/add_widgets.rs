//! Operations on a widget selection, and the rules about what can hold what.
//!
//! This module used to draw the fixed palette: a button for every
//! [`WidgetType`], forty-three of them, under the widget tree. The palette is
//! now a popover on each branch (see [`crate::views::widget_picker`]) and the
//! batch controls live in [`crate::views::inspector`], so what is left here is
//! the model behind both — [`get_available_types`] — plus the updates that
//! apply to a whole selection.

use crate::data_structures::properties::messages::PropertyChange;
use crate::data_structures::types::types::{WidgetId, WidgetType};
use crate::data_structures::widget_hierarchy::WidgetHierarchy;
use crate::enum_builder::TypeSystem;
use iced::Task;
// Application messages
#[derive(Debug, Clone)]
pub enum Message {
    // Wrapping operations
    WrapSelectedInContainer(WidgetType), // Wraps selection in Row/Column/MouseArea/Tooltip

    // Batch editing operations
    BatchPropertyChanged(PropertyChange), // Applies property to all selected widgets
}

pub fn update<'a>(
    hierarchy: &'a mut WidgetHierarchy,
    type_system: &'a mut TypeSystem,
    message: Message,
) -> Task<Message> {
    match message {
        Message::WrapSelectedInContainer(container_type) => {
            match hierarchy.wrap_selected_in_container(container_type) {
                Ok(_) => {}
                Err(_) => {}
            }
        }

        Message::BatchPropertyChanged(change) => {
            hierarchy.apply_property_to_all_selected(change, &type_system);
        }
    }
    Task::none()
}

/// Every kind of widget, in the order they are offered.
pub const KINDS: [WidgetType; 56] = [
    WidgetType::Container,
    WidgetType::Scrollable,
    WidgetType::Collapsible,
    WidgetType::CollapsibleGroup,
    WidgetType::Popover,
    WidgetType::Menu,
    WidgetType::Layer,
    WidgetType::Toast,
    WidgetType::Dialog,
    WidgetType::Drawer,
    WidgetType::Snackbar,
    WidgetType::Row,
    WidgetType::Column,
    WidgetType::Stack,
    WidgetType::Split,
    WidgetType::PaneGrid,
    WidgetType::Responsive,
    WidgetType::Float,
    WidgetType::Hover,
    WidgetType::Sticky,
    WidgetType::Opaque,
    WidgetType::Sensor,
    WidgetType::Themer,
    WidgetType::Grid,
    WidgetType::Button,
    WidgetType::Text,
    WidgetType::RichText,
    WidgetType::TextEditor,
    WidgetType::TextInput,
    WidgetType::Checkbox,
    WidgetType::Radio,
    WidgetType::Slider,
    WidgetType::VerticalSlider,
    WidgetType::ProgressBar,
    WidgetType::Toggler,
    WidgetType::PickList,
    WidgetType::DatePicker,
    WidgetType::Space,
    WidgetType::Rule,
    WidgetType::Image,
    WidgetType::ImageViewer,
    WidgetType::Svg,
    WidgetType::Tooltip,
    WidgetType::ComboBox,
    WidgetType::Markdown,
    WidgetType::MouseArea,
    WidgetType::Pin,
    WidgetType::Table,
    WidgetType::DataTable,
    WidgetType::QRCode,
    WidgetType::Icon,
    WidgetType::Badge,
    WidgetType::Alert,
    WidgetType::Spinner,
    WidgetType::TabBar,
    WidgetType::ViewReference,
];

/// The kinds that can be put into the selected widget.
pub fn get_available_types(hierarchy: &WidgetHierarchy, parent_id: &WidgetId) -> Vec<WidgetType> {
    let on_moonveil = hierarchy.looks().moon().is_some();
    KINDS
        .into_iter()
        .filter(|kind| on_moonveil || !crate::logic::parts::only_moonveils(*kind))
        .filter(|kind| hierarchy.can_add_child(*parent_id, *kind))
        .collect()
}
