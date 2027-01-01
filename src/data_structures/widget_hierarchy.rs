use iced::{Length, Padding};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::data_structures::properties::messages::*;
use crate::data_structures::properties::properties::CommonProperties;
use crate::data_structures::types::types::*;
use crate::design_system::{Design, DesignSystem, Prop};
use crate::design_system::resolve::{Look, Looks};
use crate::enum_builder::TypeSystem;

/// A list of structs in a view's state, for a table to show.
#[derive(Debug, Clone, PartialEq)]
pub struct ListOfItems {
    /// Rust for it, as in `self.orders`.
    pub code: String,
    /// The struct that is in it.
    pub item: uuid::Uuid,
}

impl std::fmt::Display for ListOfItems {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code.trim_start_matches("self."))
    }
}

/// Central widget hierarchy manager - Simplified to use only IDs
#[derive(Serialize, Deserialize)]
pub struct WidgetHierarchy {
    root: Widget,
    /// Transient — not persisted; always reset to {root_id} on load.
    #[serde(skip, default)]
    selected_ids: HashSet<WidgetId>,
    /// What somebody else just put here, for the preview to outline. Transient.
    #[serde(skip, default)]
    pub fresh: HashSet<WidgetId>,
    /// Transient — recomputed from the widget tree via recompute_next_id() on load.
    #[serde(skip, default)]
    next_id: usize,
    /// Transient — UI editing cache.
    #[serde(skip, default)]
    pub common_properties: Option<CommonProperties>,
    /// Transient — see [`Self::refresh_looks`].
    #[serde(skip, default)]
    looks: Looks,
    /// The lists in the view's state that a table can show. Transient too.
    #[serde(skip)]
    pub lists: Vec<ListOfItems>,
    /// The widgets whose press sets off a flow. Transient too.
    #[serde(skip)]
    pub pressed: HashSet<WidgetId>,
}

impl WidgetHierarchy {
    pub fn new(root_type: WidgetType) -> Self {
        let mut selected_ids = HashSet::new();
        selected_ids.insert(WidgetId(0)); // Start with root selected

        Self {
            root: Widget::new(root_type, WidgetId(0)),
            selected_ids,
            fresh: HashSet::new(),
            next_id: 1,
            common_properties: None,
            looks: Looks::default(),
            lists: Vec::new(),
            pressed: HashSet::new(),
        }
    }

    /// Call after deserialization to recompute transient fields from the widget tree.
    pub fn post_load(&mut self) {
        crate::design_system::upgrade(&mut self.root);
        crate::schema::each_widget_mut(&mut self.root, &mut |widget| widget.properties.post_load());
        self.follow_panes();
        self.next_id = self.max_id_recursive(&self.root) + 1;
        let root_id = self.root.id;
        self.selected_ids.clear();
        self.selected_ids.insert(root_id);
    }

    fn max_id_recursive(&self, widget: &Widget) -> usize {
        let mut max = widget.id.0;
        for child in &widget.children {
            max = max.max(self.max_id_recursive(child));
        }
        max
    }

    pub fn root(&self) -> &Widget {
        &self.root
    }

    pub fn root_mut(&mut self) -> &mut Widget {
        &mut self.root
    }

    pub fn selected_ids(&self) -> &HashSet<WidgetId> {
        &self.selected_ids
    }

    pub fn set_selected_ids(&mut self, ids: HashSet<WidgetId>) {
        // Filter to only valid IDs
        self.selected_ids = ids
            .into_iter()
            .filter(|id| self.widget_exists(*id))
            .collect();

        self.common_properties = Some(self.get_common_properties());
    }

    pub fn get_single_selected(&self) -> Option<&Widget> {
        if self.selected_ids.len() == 1 {
            let id = self.selected_ids.iter().next()?;
            self.get_widget_by_id(*id)
        } else {
            None
        }
    }

    pub fn get_widget_by_id(&self, id: WidgetId) -> Option<&Widget> {
        fn find_widget(widget: &Widget, target_id: WidgetId) -> Option<&Widget> {
            if widget.id == target_id {
                return Some(widget);
            }
            for child in &widget.children {
                if let Some(found) = find_widget(child, target_id) {
                    return Some(found);
                }
            }
            None
        }
        find_widget(&self.root, id)
    }

    pub fn get_widget_by_id_mut(&mut self, id: WidgetId) -> Option<&mut Widget> {
        fn find_widget_mut(widget: &mut Widget, target_id: WidgetId) -> Option<&mut Widget> {
            if widget.id == target_id {
                return Some(widget);
            }
            for child in &mut widget.children {
                if let Some(found) = find_widget_mut(child, target_id) {
                    return Some(found);
                }
            }
            None
        }
        find_widget_mut(&mut self.root, id)
    }

    pub fn widget_exists(&self, id: WidgetId) -> bool {
        self.get_widget_by_id(id).is_some()
    }

    pub fn can_add_child(&self, parent_id: WidgetId, widget_type: WidgetType) -> bool {
        self.check_accepts_child(parent_id, widget_type, false).is_ok()
    }

    /// Whether `parent_id` will take a `child_type`, and why not when it will not.
    ///
    /// This is the one place the rules live. `can_add_child` asks it on behalf
    /// of the palette, `move_widget` on behalf of a drag, and the tree asks it
    /// to decide whether to draw a drop as accepted — so a widget cannot be
    /// dragged somewhere the palette would have refused, which is what let a
    /// second child into a Container.
    ///
    /// `reordering` says the child is already this parent's, and so is not
    /// asking for a new slot.
    pub fn check_accepts_child(
        &self,
        parent_id: WidgetId,
        child_type: WidgetType,
        reordering: bool,
    ) -> Result<(), String> {
        let Some(parent) = self.get_widget_by_id(parent_id) else {
            return Err("Parent not found".into());
        };
        // Reordering inside the parent it already belongs to needs no slot.
        let taken = if reordering { 0 } else { parent.children.len() };
        self.takes_child(parent, child_type, taken)
    }

    /// The same for a parent that has this many children so far.
    pub fn takes_child(
        &self,
        parent: &Widget,
        child_type: WidgetType,
        taken: usize,
    ) -> Result<(), String> {
        if !can_have_children(&parent.widget_type) {
            return Err(format!("{:?} cannot have children", parent.widget_type));
        }

        // The root is a container the project cannot replace, so it takes only
        // the handful of widgets that make sense as a whole view.
        let (capacity, allowed): (Option<usize>, Option<&[WidgetType]>) = if parent.id
            == self.root.id
        {
            (
                Some(1),
                Some(&[
                    WidgetType::Column,
                    WidgetType::Row,
                    WidgetType::Stack,
                    WidgetType::Split,
                    WidgetType::PaneGrid,
                    WidgetType::Responsive,
                    WidgetType::Dialog,
                    WidgetType::Drawer,
                    WidgetType::Snackbar,
                ]),
            )
        } else {
            match parent.widget_type {
                // A scrollable scrolls one thing, and that thing has to be
                // something that can hold the rest of the content.
                WidgetType::Scrollable => (
                    Some(1),
                    Some(&[
                        WidgetType::Column,
                        WidgetType::Row,
                        WidgetType::Container,
                        WidgetType::Collapsible,
                        WidgetType::CollapsibleGroup,
                        WidgetType::Popover,
                        WidgetType::Menu,
                        WidgetType::Layer,
                        WidgetType::Toast,
                        WidgetType::Split,
                        WidgetType::Responsive,
                        WidgetType::Float,
                        WidgetType::Sensor,
                    ]),
                ),
                WidgetType::CollapsibleGroup => (None, Some(&[WidgetType::Collapsible])),
                WidgetType::RichText => (None, Some(&[WidgetType::Text])),
                // The rows of the menu it opens.
                WidgetType::Button if parent.properties.menu_item_kind == crate::data_structures::types::type_implementations::MenuItemKind::Submenu => {
                    (None, None)
                }

                // One child: the thing being wrapped.
                WidgetType::Container
                | WidgetType::Button
                | WidgetType::Collapsible
                | WidgetType::Layer
                | WidgetType::Float
                | WidgetType::Sticky
                | WidgetType::Opaque
                | WidgetType::Snackbar
                | WidgetType::Sensor
                | WidgetType::MouseArea
                | WidgetType::Pin => (Some(1), None),

                // Two: a trigger and its content, two panes, or the hovered
                // element and the tip.
                WidgetType::Popover
                | WidgetType::Hover
                | WidgetType::Split
                | WidgetType::Responsive
                | WidgetType::Tooltip => (Some(2), None),

                // A dialog and a drawer take the page, what is on them and then
                // their buttons. Menu takes a trigger and then one child per row; Toast one
                // child per notification; the rest are plain layouts.
                _ => (None, None),
            }
        };

        if let Some(allowed) = allowed
            && !allowed.contains(&child_type)
        {
            return Err(format!(
                "{:?} does not hold a {child_type:?}",
                parent.widget_type
            ));
        }

        if let Some(capacity) = capacity
            && taken >= capacity
        {
            return Err(match capacity {
                1 => format!("{:?} holds a single child", parent.widget_type),
                _ => format!(
                    "{:?} holds no more than {capacity} children",
                    parent.widget_type
                ),
            });
        }

        Ok(())
    }

    pub fn add_child(
        &mut self,
        parent_id: WidgetId,
        widget_type: WidgetType,
    ) -> Result<WidgetId, String> {
        if !self.can_add_child(parent_id, widget_type) {
            if parent_id == self.root.id {
                if self.root.children.is_empty() {
                    return Err(
                        "Root container can only have Column, Row, Stack, Split, PaneGrid, Responsive, Dialog, Drawer, or Snackbar as its first child"
                            .to_string(),
                    );
                } else {
                    return Err("Root container can only have one child".to_string());
                }
            } else {
                return Err(format!("Cannot add {:?} to this parent", widget_type));
            }
        }

        let child_id = WidgetId(self.next_id);
        self.next_id += 1;
        let mut child = Widget::new(widget_type, child_id);
        if self.looks.system() == DesignSystem::Moonveil {
            // Its standard sizes are not iced's.
            child.properties.toggler_size = ::moonveil::widget::toggle::size::DEFAULT;
            child.properties.toggler_spacing = child.properties.toggler_size / 2.0;
            child.properties.slider_height = 20.0;
            child.properties.slider_width = 20.0;
        }

        // Check if parent is under a scrollable and handle accordingly
        if let Some((_, scroll_dir)) = self.get_scrollable_ancestor_info(parent_id) {
            let should_block_height = match scroll_dir {
                iced::widget::scrollable::Direction::Vertical(_) => true,
                iced::widget::scrollable::Direction::Both { .. } => true,
                iced::widget::scrollable::Direction::Horizontal(_) => false,
            };

            let should_block_width = match scroll_dir {
                iced::widget::scrollable::Direction::Horizontal(_) => true,
                iced::widget::scrollable::Direction::Both { .. } => true,
                iced::widget::scrollable::Direction::Vertical(_) => false,
            };

            if should_block_height {
                let orig = child.properties.height;
                if matches!(orig, Length::Fill | Length::FillPortion(_)) {
                    child.properties.saved_height_before_scrollable = Some(orig);
                    child.properties.height = Length::Shrink;
                }
            }

            if should_block_width {
                let orig = child.properties.width;
                if matches!(orig, Length::Fill | Length::FillPortion(_)) {
                    child.properties.saved_width_before_scrollable = Some(orig);
                    child.properties.width = Length::Shrink;
                }
            }
        }

        if let Some(parent) = self.get_widget_by_id_mut(parent_id) {
            parent.children.push(child);
            Ok(child_id)
        } else {
            Err("Parent widget not found".to_string())
        }
    }

    /// Inserts a whole subtree under `parent_id`, at `index`.
    ///
    /// The subtree arrives with whatever ids it was copied under, which will
    /// collide with the ones already here — so every widget in it is given a
    /// fresh id before it goes in. Only the root of the subtree is checked
    /// against the parent's rules: the children were already a legal
    /// arrangement when they were copied, and re-checking them would reject a
    /// paste for the shape it is *supposed* to reproduce.
    pub fn insert_subtree(
        &mut self,
        parent_id: WidgetId,
        mut subtree: Widget,
        index: usize,
    ) -> Result<WidgetId, String> {
        if !self.can_add_child(parent_id, subtree.widget_type) {
            return Err(format!(
                "Cannot paste {:?} into this parent",
                subtree.widget_type
            ));
        }

        let new_id = self.reassign_ids(&mut subtree);

        let Some(parent) = self.get_widget_by_id_mut(parent_id) else {
            return Err("Parent widget not found".to_string());
        };

        let index = index.min(parent.children.len());
        parent.children.insert(index, subtree);

        Ok(new_id)
    }

    /// Gives every widget in a subtree an id this hierarchy has not used,
    /// returning the new id of its root.
    fn reassign_ids(&mut self, widget: &mut Widget) -> WidgetId {
        let id = WidgetId(self.next_id);
        self.next_id += 1;
        widget.id = id;

        for child in &mut widget.children {
            self.reassign_ids(child);
        }

        id
    }

    pub fn delete_widget(&mut self, id: WidgetId) -> Result<(), String> {
        if id == self.root.id {
            return Err("Cannot delete root widget".to_string());
        }

        if let Some(parent_id) = self.find_parent_id(id) {
            if let Some(parent) = self.get_widget_by_id_mut(parent_id) {
                parent.children.retain(|child| child.id != id);

                // Remove from selection
                self.selected_ids.remove(&id);

                // If nothing selected, select parent
                if self.selected_ids.is_empty() {
                    self.selected_ids.insert(parent_id);
                }

                Ok(())
            } else {
                Err("Parent widget not found".to_string())
            }
        } else {
            Err("Cannot find parent of widget".to_string())
        }
    }

    pub fn find_parent_id(&self, child_id: WidgetId) -> Option<WidgetId> {
        fn find_parent(widget: &Widget, target_id: WidgetId) -> Option<WidgetId> {
            for child in &widget.children {
                if child.id == target_id {
                    return Some(widget.id);
                }
                if let Some(parent_id) = find_parent(child, target_id) {
                    return Some(parent_id);
                }
            }
            None
        }
        find_parent(&self.root, child_id)
    }

    /// Applies an edit, and records any property it moved that a role could
    /// decide as one this widget decides for itself.
    pub fn apply_property_change(
        &mut self,
        id: WidgetId,
        change: PropertyChange,
        type_system: &TypeSystem,
    ) {
        // Special handling for scrollable direction changes
        if let PropertyChange::ScrollableDirection(new_dir) = change.clone() {
            if let Some(widget) = self.get_widget_by_id_mut(id) {
                widget.properties.scroll_dir = new_dir;
            }
            // Re-sanitize the subtree with new direction
            self.sanitize_subtree_for_scrollable(id);
            return;
        }

        // Handle height changes under scrollable
        if let PropertyChange::Height(h) = change.clone() {
            if let Some((_, scroll_dir)) = self.get_scrollable_ancestor_info(id) {
                let should_block = match scroll_dir {
                    iced::widget::scrollable::Direction::Vertical(_) => true,
                    iced::widget::scrollable::Direction::Both { .. } => true,
                    iced::widget::scrollable::Direction::Horizontal(_) => false,
                };

                if should_block && matches!(h, Length::Fill | Length::FillPortion(_)) {
                    if let Some(w) = self.get_widget_by_id_mut(id) {
                        if w.properties.saved_height_before_scrollable.is_none() {
                            w.properties.saved_height_before_scrollable = Some(h);
                        }
                        w.properties.height = Length::Shrink;
                    }
                    return;
                }
            }
        }

        // Handle width changes under scrollable
        if let PropertyChange::Width(w) = change.clone() {
            if let Some((_, scroll_dir)) = self.get_scrollable_ancestor_info(id) {
                let should_block = match scroll_dir {
                    iced::widget::scrollable::Direction::Horizontal(_) => true,
                    iced::widget::scrollable::Direction::Both { .. } => true,
                    iced::widget::scrollable::Direction::Vertical(_) => false,
                };

                if should_block && matches!(w, Length::Fill | Length::FillPortion(_)) {
                    if let Some(widget) = self.get_widget_by_id_mut(id) {
                        if widget.properties.saved_width_before_scrollable.is_none() {
                            widget.properties.saved_width_before_scrollable = Some(w);
                        }
                        widget.properties.width = Length::Shrink;
                    }
                    return;
                }
            }
        }

        let looks = std::mem::take(&mut self.looks);
        if let Some(widget) = self.get_widget_by_id_mut(id) {
            looks.edit(widget, |widget| {
                apply_property_change(&mut widget.properties, change, type_system)
            });
        }
        self.looks = looks;
    }

    /// Gives every pane grid a pane for each child.
    fn follow_panes(&mut self) {
        crate::schema::each_widget_mut(&mut self.root, &mut |widget| {
            if widget.widget_type == WidgetType::PaneGrid {
                let count = widget.children.len();
                let props = &mut widget.properties;
                let (layout, share) = (props.pane_layout, props.pane_first_share);
                crate::panes::Panes::follow(&mut props.panes, count, layout, share);
            }
        });
    }

    /// Works out again what every widget looks like. Called after any edit to
    /// the tree or the design.
    pub fn refresh_looks(&mut self, design: &Design) {
        self.looks = Looks::resolve(&self.root, design);
        self.follow_panes();

        // What a selection has in common is read off the looks.
        if self.common_properties.is_some() {
            self.update_uniform_values();
        }
        self.refresh_snackbars();
    }

    /// Has the snackbars show the messages there are now.
    pub fn refresh_snackbars(&mut self) {
        let looks = &self.looks;
        crate::schema::each_widget_mut(&mut self.root, &mut |widget| {
            if widget.widget_type != WidgetType::Snackbar {
                return;
            }
            let style = looks.look(widget).style;
            let variant = crate::design_system::moonveil::snackbar_variant(style.as_deref());
            let props = &mut widget.properties;
            // What it reports is made where it is drawn.
            let action = (!props.snackbar_action.is_empty())
                .then(|| (props.snackbar_action.as_str(), crate::views::preview::Message::Noop));
            props.snackbar_cards.show(&props.snackbar_messages, props.snackbar_corner.into(), variant, action);
        });
    }

    /// Makes a property a widget's own, starting from what is on screen.
    pub fn pin(&mut self, id: WidgetId, prop: Prop) {
        let looks = std::mem::take(&mut self.looks);
        if let Some(widget) = self.get_widget_by_id_mut(id) {
            looks.pin(widget, prop);
        }
        self.looks = looks;
    }

    pub fn looks(&self) -> &Looks {
        &self.looks
    }

    /// What one widget looks like, once its section has had its say.
    pub fn look(&self, widget: &Widget) -> Look {
        self.looks.look(widget)
    }

    pub fn move_widget(
        &mut self,
        id: WidgetId,
        new_parent_id: WidgetId,
        mut new_index: usize,
    ) -> Result<(), String> {
        if id == self.root.id {
            return Err("Cannot move root widget".into());
        }
        if !self.widget_exists(id) {
            return Err("Widget to move not found".into());
        }
        if !self.widget_exists(new_parent_id) {
            return Err("New parent not found".into());
        }

        // Prevent cycles: cannot move a node into its own subtree
        if self.is_descendant(id, new_parent_id) {
            return Err("Cannot move a widget into its own descendant".into());
        }

        // The same rules the palette uses, so a drag cannot put a widget
        // somewhere that adding it would have refused.
        let moving_ty = self.get_widget_by_id(id).unwrap().widget_type;
        let reordering = self.find_parent_id(id) == Some(new_parent_id);
        self.check_accepts_child(new_parent_id, moving_ty, reordering)?;

        if new_parent_id == self.root.id {
            // The root holds one child, so there is only one index to hold it.
            new_index = 0;
        }

        // Detach node from current parent
        let old_parent_id = self.find_parent_id(id).ok_or("Old parent not found")?;
        let node = self.remove_and_return(id).ok_or("Failed to detach node")?;

        // If moving within the same parent and we removed a lower index, fix target index
        if old_parent_id == new_parent_id {
            let siblings_len = self.get_widget_by_id(new_parent_id).unwrap().children.len();
            // After removal, children length decreased by 1. Clamp index accordingly.
            new_index = new_index.min(siblings_len);
        } else {
            let siblings_len = self.get_widget_by_id(new_parent_id).unwrap().children.len();
            new_index = new_index.min(siblings_len);
        }

        // Insert into new parent
        let parent = self
            .get_widget_by_id_mut(new_parent_id)
            .ok_or("New parent not found")?;
        parent.children.insert(new_index, node);

        Ok(())
    }

    fn is_descendant(&self, ancestor: WidgetId, candidate: WidgetId) -> bool {
        fn walk(w: &Widget, anc: WidgetId, cand: WidgetId) -> bool {
            if w.id == anc {
                return contains(&w.children, cand);
            }
            for c in &w.children {
                if walk(c, anc, cand) {
                    return true;
                }
            }
            false
        }
        fn contains(children: &[Widget], id: WidgetId) -> bool {
            for c in children {
                if c.id == id {
                    return true;
                }
                if contains(&c.children, id) {
                    return true;
                }
            }
            false
        }
        walk(&self.root, ancestor, candidate)
    }

    /// Remove a node from the tree and return it.
    fn remove_and_return(&mut self, id: WidgetId) -> Option<Widget> {
        fn take_from(parent: &mut Widget, id: WidgetId) -> Option<Widget> {
            if let Some(pos) = parent.children.iter().position(|c| c.id == id) {
                return Some(parent.children.remove(pos));
            }
            for c in &mut parent.children {
                if let Some(found) = take_from(c, id) {
                    return Some(found);
                }
            }
            None
        }
        if id == self.root.id {
            return None;
        }
        take_from(&mut self.root, id)
    }

    /// Toggle Row<->Column and Container<->Scrollable without resetting props/children
    pub fn swap_kind(&mut self, id: WidgetId) {
        let old_type;
        {
            let w = match self.get_widget_by_id(id) {
                Some(w) => w,
                None => return,
            };
            old_type = w.widget_type;
        }

        if let Some(w) = self.get_widget_by_id_mut(id) {
            let new_type = match w.widget_type {
                WidgetType::Row => WidgetType::Column,
                WidgetType::Column => WidgetType::Row,
                WidgetType::Container => WidgetType::Scrollable,
                WidgetType::Scrollable => WidgetType::Container,
                _ => w.widget_type,
            };

            if new_type != w.widget_type {
                w.widget_type = new_type;
                w.name = format!("{:?}", w.widget_type);
            }
        }

        // If we just became a Scrollable, clamp subtree.
        if let Some(w) = self.get_widget_by_id(id) {
            if matches!(w.widget_type, WidgetType::Scrollable) {
                self.sanitize_subtree_for_scrollable(id);
                return;
            }
        }

        // If we were a Scrollable and swapped back to Container, restore subtree.
        if matches!(old_type, WidgetType::Scrollable) {
            self.restore_subtree_after_scrollable(id);
        }
    }

    // Get the scrollable direction of the nearest scrollable ancestor (if any)
    pub fn get_scrollable_ancestor_info(
        &self,
        mut id: WidgetId,
    ) -> Option<(WidgetId, iced::widget::scrollable::Direction)> {
        while let Some(parent_id) = self.find_parent_id(id) {
            if let Some(parent) = self.get_widget_by_id(parent_id) {
                if matches!(parent.widget_type, WidgetType::Scrollable) {
                    return Some((parent_id, parent.properties.scroll_dir));
                }
                id = parent_id;
            } else {
                break;
            }
        }
        None
    }

    // Force all descendants of a Scrollable to NOT fill vertically
    fn sanitize_subtree_for_scrollable(&mut self, root_scrollable_id: WidgetId) {
        // Get the scrollable's direction
        let scroll_dir = if let Some(scrollable) = self.get_widget_by_id(root_scrollable_id) {
            scrollable.properties.scroll_dir
        } else {
            return;
        };

        fn clamp_descendants(widget: &mut Widget, scroll_dir: iced::widget::scrollable::Direction) {
            let should_block_height = match scroll_dir {
                iced::widget::scrollable::Direction::Vertical(_) => true,
                iced::widget::scrollable::Direction::Both { .. } => true,
                iced::widget::scrollable::Direction::Horizontal(_) => false,
            };

            let should_block_width = match scroll_dir {
                iced::widget::scrollable::Direction::Horizontal(_) => true,
                iced::widget::scrollable::Direction::Both { .. } => true,
                iced::widget::scrollable::Direction::Vertical(_) => false,
            };

            // Handle height
            if should_block_height {
                match widget.properties.height {
                    Length::Fill | Length::FillPortion(_) => {
                        if widget.properties.saved_height_before_scrollable.is_none() {
                            widget.properties.saved_height_before_scrollable =
                                Some(widget.properties.height);
                        }
                        widget.properties.height = Length::Shrink;
                    }
                    _ => {}
                }
            } else {
                // Restore height if we're not blocking it anymore
                if let Some(h) = widget.properties.saved_height_before_scrollable.take() {
                    widget.properties.height = h;
                }
            }

            // Handle width
            if should_block_width {
                match widget.properties.width {
                    Length::Fill | Length::FillPortion(_) => {
                        if widget.properties.saved_width_before_scrollable.is_none() {
                            widget.properties.saved_width_before_scrollable =
                                Some(widget.properties.width);
                        }
                        widget.properties.width = Length::Shrink;
                    }
                    _ => {}
                }
            } else {
                // Restore width if we're not blocking it anymore
                if let Some(w) = widget.properties.saved_width_before_scrollable.take() {
                    widget.properties.width = w;
                }
            }

            // Recurse to children
            for child in &mut widget.children {
                clamp_descendants(child, scroll_dir);
            }
        }

        if let Some(scrollable) = self.get_widget_by_id_mut(root_scrollable_id) {
            for child in &mut scrollable.children {
                clamp_descendants(child, scroll_dir);
            }
        }
    }

    // Restore any saved heights or widths after leaving a Scrollable subtree, or when a Scrollable Direction is changed.
    fn restore_subtree_after_scrollable(&mut self, root_container_id: WidgetId) {
        fn restore(widget: &mut Widget) {
            // Restore both saved dimensions
            if let Some(h) = widget.properties.saved_height_before_scrollable.take() {
                widget.properties.height = h;
            }
            if let Some(w) = widget.properties.saved_width_before_scrollable.take() {
                widget.properties.width = w;
            }
            for child in &mut widget.children {
                restore(child);
            }
        }
        if let Some(container) = self.get_widget_by_id_mut(root_container_id) {
            for child in &mut container.children {
                restore(child);
            }
        }
    }

    /// Validates that all selected widgets can be wrapped together
    pub fn validate_wrapping(&self) -> Result<WidgetId, String> {
        // Need at least one widget selected
        if self.selected_ids.is_empty() {
            return Err("No widgets selected".to_string());
        }

        // Can't wrap root
        if self.selected_ids.contains(&self.root.id) {
            return Err("Cannot wrap root widget".to_string());
        }

        // All selected widgets must share the same parent
        let parent_ids: std::collections::HashSet<_> = self
            .selected_ids
            .iter()
            .filter_map(|&id| self.find_parent_id(id))
            .collect();

        if parent_ids.len() != 1 {
            return Err("Selected widgets must have the same parent".to_string());
        }

        let parent_id = *parent_ids.iter().next().unwrap();
        Ok(parent_id)
    }

    /// Wraps selected widgets in a new container
    pub fn wrap_selected_in_container(
        &mut self,
        container_type: WidgetType,
    ) -> Result<WidgetId, String> {
        // Validate before making any changes
        let parent_id = self.validate_wrapping()?;

        // Validation for tooltip - takes 2 children
        if container_type == WidgetType::Tooltip && self.selected_ids.len() != 2 {
            return Err("Tooltip takes 2 widgets selected".to_string());
        }

        // Validation for MouseArea - takes 1 child
        if container_type == WidgetType::MouseArea && self.selected_ids.len() != 1 {
            return Err("MouseArea takes 1 widget selected".to_string());
        }

        // CRITICAL: Extract data from self before taking mutable borrow
        let selected_ids = self.selected_ids.clone();
        let wrapper_id = WidgetId(self.next_id);
        self.next_id += 1;

        let parent = self
            .get_widget_by_id_mut(parent_id)
            .ok_or("Parent not found")?;

        // Find indices of selected widgets in parent's children
        let mut selected_indices: Vec<usize> = parent
            .children
            .iter()
            .enumerate()
            .filter(|(_, child)| selected_ids.contains(&child.id)) // Use cloned set
            .map(|(i, _)| i)
            .collect();

        if selected_indices.is_empty() {
            return Err("No valid widgets to wrap".to_string());
        }

        selected_indices.sort_unstable(); // Ensure consistent order

        // Extract the selected widgets (in order)
        let first_index = selected_indices[0];
        let mut widgets_to_wrap = Vec::new();

        // Remove in reverse order to maintain indices
        for &idx in selected_indices.iter().rev() {
            let widget = parent.children.remove(idx);
            widgets_to_wrap.push(widget);
        }
        widgets_to_wrap.reverse();

        let mut wrapper = Widget::new(container_type, wrapper_id);
        wrapper.children = widgets_to_wrap;

        parent.children.insert(first_index, wrapper);

        self.selected_ids.clear();
        self.selected_ids.insert(wrapper_id);

        Ok(wrapper_id)
    }

    /// Gets all widgets that are currently selected
    pub fn get_selected_widgets(&self) -> Vec<&Widget> {
        self.selected_ids
            .iter()
            .filter_map(|&id| self.get_widget_by_id(id))
            .collect()
    }

    /// Finds properties that are common across all selected widgets
    pub fn get_common_properties(&self) -> CommonProperties {
        let selected = self.get_selected_widgets();

        if selected.is_empty() {
            return CommonProperties::default();
        }

        // Start with all possible properties as "common"
        // Then eliminate any that aren't shared by ALL selected widgets
        CommonProperties::from_widgets(&selected, &self.looks)
    }

    /// Reads the shared values again, keeping what is half typed.
    fn update_uniform_values(&mut self) {
        let fresh = self.get_common_properties();

        if let Some(old) = self.common_properties.take() {
            self.common_properties = Some(CommonProperties {
                draft_fixed_width: old.draft_fixed_width,
                draft_fixed_height: old.draft_fixed_height,
                draft_fill_portion_width: old.draft_fill_portion_width,
                draft_fill_portion_height: old.draft_fill_portion_height,
                ..fresh
            });
        }
    }

    /// Applies a property change to all currently selected widgets
    pub fn apply_property_to_all_selected(
        &mut self,
        change: PropertyChange,
        type_system: &TypeSystem,
    ) {
        // Clone the selected IDs to avoid borrow checker issues
        let selected_ids: Vec<WidgetId> = self.selected_ids.iter().copied().collect();

        for widget_id in selected_ids {
            self.apply_property_change(widget_id, change.clone(), type_system);
        }

        match change {
            // Height / Width
            PropertyChange::Height(length) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.uniform_height = Some(length);
                }
            }
            PropertyChange::Width(width) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.uniform_width = Some(width);
                }
            }
            PropertyChange::DraftFixedHeight(height) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.draft_fixed_height = height;
                }
            }
            PropertyChange::DraftFillPortionHeight(height) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.draft_fill_portion_height = height;
                }
            }
            PropertyChange::DraftFixedWidth(width) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.draft_fixed_width = width;
                }
            }
            PropertyChange::DraftFillPortionWidth(width) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.draft_fill_portion_width = width;
                }
            }

            //Spacing
            PropertyChange::Spacing(spacing) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.uniform_spacing = Some(spacing);
                }
            }

            // Padding
            PropertyChange::PaddingMode(mode) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.uniform_padding_mode = Some(mode);
                }
            }
            PropertyChange::PaddingUniform(v) => {
                if let Some(prop) = &mut self.common_properties {
                    if let Some(padding) = &mut prop.uniform_padding {
                        *padding = Padding::new(v);
                    }
                }
            }
            PropertyChange::PaddingVertical(v) => {
                if let Some(prop) = &mut self.common_properties {
                    if let Some(padding) = &mut prop.uniform_padding {
                        padding.top = v;
                        padding.bottom = v;
                    }
                }
            }
            PropertyChange::PaddingHorizontal(v) => {
                if let Some(prop) = &mut self.common_properties {
                    if let Some(padding) = &mut prop.uniform_padding {
                        padding.left = v;
                        padding.right = v;
                    }
                }
            }
            PropertyChange::PaddingTop(v) => {
                if let Some(prop) = &mut self.common_properties {
                    if let Some(padding) = &mut prop.uniform_padding {
                        padding.top = v;
                    }
                }
            }
            PropertyChange::PaddingBottom(v) => {
                if let Some(prop) = &mut self.common_properties {
                    if let Some(padding) = &mut prop.uniform_padding {
                        padding.bottom = v;
                    }
                }
            }
            PropertyChange::PaddingLeft(v) => {
                if let Some(prop) = &mut self.common_properties {
                    if let Some(padding) = &mut prop.uniform_padding {
                        padding.left = v;
                    }
                }
            }
            PropertyChange::PaddingRight(v) => {
                if let Some(prop) = &mut self.common_properties {
                    if let Some(padding) = &mut prop.uniform_padding {
                        padding.right = v;
                    }
                }
            }

            // The whole selection now carries this style, so the picker that
            // set it should say so rather than still reading "mixed".
            PropertyChange::CustomStyle(style) => {
                if let Some(prop) = &mut self.common_properties {
                    prop.uniform_custom_style = style;
                }
            }
            _ => {}
        }
    }
}

fn can_have_children(widget_type: &WidgetType) -> bool {
    matches!(
        widget_type,
        WidgetType::Container
            | WidgetType::Row
            | WidgetType::Column
            | WidgetType::Scrollable
            | WidgetType::Collapsible
            | WidgetType::CollapsibleGroup
            | WidgetType::Popover
            | WidgetType::Menu
            | WidgetType::Layer
            | WidgetType::Toast
            | WidgetType::Split
            | WidgetType::PaneGrid
            | WidgetType::Responsive
            | WidgetType::Tooltip
            | WidgetType::Stack
            | WidgetType::Themer
            | WidgetType::Grid
            | WidgetType::Float
            | WidgetType::Hover
            | WidgetType::Sticky
            | WidgetType::Opaque
            | WidgetType::Dialog
            | WidgetType::Drawer
            | WidgetType::Snackbar
            | WidgetType::RichText
            | WidgetType::Sensor
            | WidgetType::MouseArea
            | WidgetType::Pin
            | WidgetType::Button
    )
}

#[cfg(test)]
mod drop_rules {
    use super::*;

    /// A column holding one of each widget the rules treat differently.
    fn fixture() -> (WidgetHierarchy, WidgetId) {
        let mut hierarchy = WidgetHierarchy::new(WidgetType::Container);
        let root = hierarchy.root().id;
        let column = hierarchy.add_child(root, WidgetType::Column).unwrap();

        (hierarchy, column)
    }

    #[test]
    fn a_container_holds_one_child_however_it_arrives() {
        let (mut hierarchy, column) = fixture();
        let container = hierarchy.add_child(column, WidgetType::Container).unwrap();
        let first = hierarchy.add_child(column, WidgetType::Text).unwrap();
        let second = hierarchy.add_child(column, WidgetType::Text).unwrap();

        assert!(hierarchy.move_widget(first, container, 0).is_ok());

        // The second is the regression: `move_widget` used to have its own
        // list of capacities, and Container was not on it.
        assert!(hierarchy.move_widget(second, container, 1).is_err());
        assert_eq!(hierarchy.get_widget_by_id(container).unwrap().children.len(), 1);

        // And the palette agrees.
        assert!(!hierarchy.can_add_child(container, WidgetType::Text));
    }

    #[test]
    fn a_button_takes_a_layout_as_its_content() {
        let (mut hierarchy, column) = fixture();
        let button = hierarchy.add_child(column, WidgetType::Button).unwrap();

        for layout in [WidgetType::Container, WidgetType::Column, WidgetType::Row] {
            assert!(
                hierarchy.can_add_child(button, layout),
                "a button should accept a {layout:?} as its content",
            );
        }

        let container = hierarchy.add_child(column, WidgetType::Container).unwrap();
        assert!(hierarchy.move_widget(container, button, 0).is_ok());
        assert_eq!(hierarchy.get_widget_by_id(button).unwrap().children.len(), 1);
    }

    #[test]
    fn a_toast_holds_a_notification_per_child() {
        let (mut hierarchy, column) = fixture();
        let toast = hierarchy.add_child(column, WidgetType::Toast).unwrap();

        assert!(hierarchy.add_child(toast, WidgetType::Container).is_ok());
        assert!(hierarchy.add_child(toast, WidgetType::Container).is_ok());

        let moved = hierarchy.add_child(column, WidgetType::Text).unwrap();
        assert!(hierarchy.move_widget(moved, toast, 2).is_ok());
        assert_eq!(hierarchy.get_widget_by_id(toast).unwrap().children.len(), 3);
    }

    #[test]
    fn reordering_inside_a_full_parent_is_not_a_new_child() {
        let (mut hierarchy, column) = fixture();
        let split = hierarchy.add_child(column, WidgetType::Split).unwrap();
        let left = hierarchy.add_child(split, WidgetType::Text).unwrap();
        hierarchy.add_child(split, WidgetType::Text).unwrap();

        // Full, but moving one of its own children is only a reorder.
        assert!(hierarchy.move_widget(left, split, 1).is_ok());
        assert_eq!(hierarchy.get_widget_by_id(split).unwrap().children.len(), 2);
    }

    #[test]
    fn a_collapsible_group_still_takes_only_collapsibles() {
        let (mut hierarchy, column) = fixture();
        let group = hierarchy
            .add_child(column, WidgetType::CollapsibleGroup)
            .unwrap();
        let stray = hierarchy.add_child(column, WidgetType::Text).unwrap();

        assert!(!hierarchy.can_add_child(group, WidgetType::Text));
        assert!(hierarchy.move_widget(stray, group, 0).is_err());
    }
}

#[cfg(test)]
mod batch_editing {
    use super::*;
    use crate::views::theme_and_stylefn_builder::ThemePaneEnum;

    fn selection(types: &[WidgetType]) -> (WidgetHierarchy, Vec<WidgetId>) {
        let mut hierarchy = WidgetHierarchy::new(WidgetType::Container);
        let root = hierarchy.root().id;
        let column = hierarchy.add_child(root, WidgetType::Column).unwrap();

        let ids: Vec<WidgetId> = types
            .iter()
            .map(|&widget_type| hierarchy.add_child(column, widget_type).unwrap())
            .collect();

        hierarchy.set_selected_ids(ids.iter().copied().collect());

        (hierarchy, ids)
    }

    #[test]
    fn a_selection_of_one_kind_offers_that_kind_of_style() {
        let (hierarchy, _) = selection(&[WidgetType::Button, WidgetType::Button]);
        let common = hierarchy.common_properties.as_ref().unwrap();

        assert_eq!(common.shared_widget_type, Some(WidgetType::Button));
        assert_eq!(
            common.shared_widget_type.and_then(ThemePaneEnum::for_widget),
            Some(ThemePaneEnum::Button),
        );
    }

    #[test]
    fn a_mixed_selection_offers_none() {
        let (hierarchy, _) = selection(&[WidgetType::Button, WidgetType::Text]);

        assert_eq!(
            hierarchy.common_properties.as_ref().unwrap().shared_widget_type,
            None,
        );
    }

    #[test]
    fn setting_a_style_applies_to_every_selected_widget() {
        let (mut hierarchy, ids) = selection(&[WidgetType::Button, WidgetType::Button]);
        let type_system = TypeSystem::new();

        hierarchy.apply_property_to_all_selected(
            PropertyChange::CustomStyle(Some("Danger".to_string())),
            &type_system,
        );

        for id in &ids {
            assert_eq!(
                hierarchy
                    .get_widget_by_id(*id)
                    .unwrap()
                    .properties
                    .custom_style_name
                    .as_deref(),
                Some("Danger"),
            );
        }

        // And the picker stops reading "mixed".
        assert_eq!(
            hierarchy
                .common_properties
                .as_ref()
                .unwrap()
                .uniform_custom_style
                .as_deref(),
            Some("Danger"),
        );
    }
}

#[cfg(test)]
mod pasting {
    use super::*;

    /// Every id in the tree, in walk order.
    fn ids(widget: &Widget, out: &mut Vec<WidgetId>) {
        out.push(widget.id);

        for child in &widget.children {
            ids(child, out);
        }
    }

    fn all_ids(hierarchy: &WidgetHierarchy) -> Vec<WidgetId> {
        let mut out = Vec::new();
        ids(hierarchy.root(), &mut out);
        out
    }

    fn assert_ids_unique(hierarchy: &WidgetHierarchy, what: &str) {
        let all = all_ids(hierarchy);
        let unique: std::collections::HashSet<_> = all.iter().copied().collect();

        assert_eq!(
            all.len(),
            unique.len(),
            "{what}: two widgets share an id, so one of them is unreachable — {all:?}"
        );
    }

    /// A row holding a column of two widgets, plus the column's JSON.
    fn fixture() -> (WidgetHierarchy, WidgetId, String) {
        let mut hierarchy = WidgetHierarchy::new(WidgetType::Container);
        let root = hierarchy.root().id;
        let row = hierarchy.add_child(root, WidgetType::Row).unwrap();
        let column = hierarchy.add_child(row, WidgetType::Column).unwrap();

        hierarchy.add_child(column, WidgetType::Text).unwrap();
        hierarchy.add_child(column, WidgetType::PickList).unwrap();

        let json = serde_json::to_string(hierarchy.get_widget_by_id(column).unwrap()).unwrap();

        (hierarchy, row, json)
    }

    #[test]
    fn a_pasted_subtree_is_its_own_widgets() {
        let (mut hierarchy, row, json) = fixture();

        let copy: Widget = serde_json::from_str(&json).unwrap();
        hierarchy.insert_subtree(row, copy, 1).unwrap();

        assert_ids_unique(&hierarchy, "after one paste");
    }

    #[test]
    fn pasting_the_same_copy_twice_makes_two_independent_subtrees() {
        let (mut hierarchy, row, json) = fixture();

        for index in 1..3 {
            let copy: Widget = serde_json::from_str(&json).unwrap();
            hierarchy.insert_subtree(row, copy, index).unwrap();
        }

        assert_ids_unique(&hierarchy, "after two pastes");
    }

    #[test]
    fn a_widget_added_after_a_paste_is_a_new_widget() {
        let (mut hierarchy, row, json) = fixture();

        let copy: Widget = serde_json::from_str(&json).unwrap();
        hierarchy.insert_subtree(row, copy, 1).unwrap();

        let added = hierarchy.add_child(row, WidgetType::Column).unwrap();

        assert_ids_unique(&hierarchy, "after pasting then adding");
        assert!(
            hierarchy.get_widget_by_id(added).unwrap().children.is_empty(),
            "a freshly added Column arrived with children"
        );
    }
}

