//! Presentación y edición de las guías de la imagen activa.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use medidas_core::{
    Document, Guide, GuideId, GuideLevel, GuideOrientation, ImageId, Point, ReferenceImage,
};

use crate::hit::Owner;
use crate::ui::Ui;

pub(crate) fn guide_points(image: &ReferenceImage, guide: &Guide) -> [Point; 2] {
    let pos = guide.position();
    match guide.orientation() {
        GuideOrientation::Horizontal => [
            Point::new(0.0, pos),
            Point::new(f64::from(image.width()), pos),
        ],
        GuideOrientation::Vertical => [
            Point::new(pos, 0.0),
            Point::new(pos, f64::from(image.height())),
        ],
    }
}

pub(crate) fn level_text(doc: &Document, image: ImageId, guide: GuideId) -> String {
    match doc.guide_level(image, guide) {
        Ok(GuideLevel::Ground) => "Suelo".into(),
        Ok(GuideLevel::Height(q) | GuideLevel::Position(q)) => q.to_string(),
        Err(error) => error.to_string(),
    }
}

pub struct GuidePanel {
    pub root: gtk::Box,
    pub list: gtk::ListBox,
    pub ground: gtk::Button,
    remove: gtk::Button,
    ids: RefCell<Vec<GuideId>>,
}

impl GuidePanel {
    pub fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let header = gtk::Label::new(Some("Guías"));
        header.add_css_class("heading");
        header.set_xalign(0.0);
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.add_css_class("boxed-list");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let ground = gtk::Button::with_label("Marcar como suelo");
        let remove = gtk::Button::with_label("Quitar guía");
        actions.append(&ground);
        actions.append(&remove);
        root.append(&header);
        root.append(&list);
        root.append(&actions);
        root.set_visible(false);
        Self {
            root,
            list,
            ground,
            remove,
            ids: RefCell::new(Vec::new()),
        }
    }

    pub fn row(&self, id: GuideId) -> Option<gtk::ListBoxRow> {
        self.ids
            .borrow()
            .iter()
            .position(|&g| g == id)
            .and_then(|index| self.list.row_at_index(index as i32))
    }
}

pub fn connect(ui: &Rc<Ui>) {
    let panel = &ui.inspector.guides;
    panel.list.connect_row_selected(glib::clone!(
        #[weak]
        ui,
        move |_, row| {
            if ui.updating.get() {
                return;
            }
            let id = row.and_then(|row| {
                ui.inspector
                    .guides
                    .ids
                    .borrow()
                    .get(row.index() as usize)
                    .copied()
            });
            if let Some(id) = id {
                ui.select(Some(Owner::Guide(id)));
            }
        }
    ));
    panel.ground.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| {
            let result = {
                let mut st = ui.state.borrow_mut();
                let (Some(img), Some(Owner::Guide(guide))) = (st.active_image(), st.selection)
                else {
                    return;
                };
                let image = img.id();
                let ground = (img.ground() != Some(guide)).then_some(guide);
                st.editor.set_ground(image, ground)
            };
            if let Err(error) = result {
                ui.toast(&error.to_string());
            }
            ui.refresh_later();
        }
    ));
    panel.remove.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| {
            if matches!(ui.state.borrow().selection, Some(Owner::Guide(_))) {
                ui.delete_selection();
            }
        }
    ));
}

impl Ui {
    pub(crate) fn update_guides(self: &Rc<Self>, rebuild: bool) {
        let panel = &self.inspector.guides;
        let rows: Vec<_> = {
            let st = self.state.borrow();
            st.active_image().map_or_else(Vec::new, |img| {
                img.guides()
                    .iter()
                    .map(|guide| (guide.id(), guide.name().to_owned()))
                    .collect()
            })
        };
        panel.root.set_visible(!rows.is_empty());
        if rebuild
            || !panel
                .ids
                .borrow()
                .iter()
                .copied()
                .eq(rows.iter().map(|&(id, _)| id))
        {
            while let Some(child) = panel.list.first_child() {
                panel.list.remove(&child);
            }
            for (id, name) in &rows {
                let id = *id;
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                let entry = gtk::Entry::new();
                entry.set_width_chars(9);
                entry.set_hexpand(true);
                entry.set_text(name);
                entry.set_tooltip_text(Some("Nombre de la guía · Intro para guardar"));
                let level = gtk::Label::new(None);
                level.set_wrap(true);
                level.set_width_chars(1);
                level.set_max_width_chars(14);
                level.set_xalign(1.0);
                row.append(&entry);
                row.append(&level);
                panel.list.append(&row);
                entry.connect_activate(glib::clone!(
                    #[weak(rename_to = ui)]
                    self,
                    move |entry| {
                        let result = {
                            let mut st = ui.state.borrow_mut();
                            let Some(image) = st.active else { return };
                            st.editor.rename_guide(image, id, entry.text().as_str())
                        };
                        if let Err(error) = result {
                            ui.toast(&error.to_string());
                        }
                        ui.refresh_later();
                    }
                ));
            }
            *panel.ids.borrow_mut() = rows.into_iter().map(|(id, _)| id).collect();
        }
        self.update_guide_labels();
    }

    pub(crate) fn update_guide_labels(&self) {
        let panel = &self.inspector.guides;
        let st = self.state.borrow();
        let Some(img) = st.active_image() else { return };
        for guide in img.guides() {
            let Some(row) = panel.row(guide.id()).and_then(|row| row.child()) else {
                continue;
            };
            if let Some(level) = row.last_child().and_downcast::<gtk::Label>() {
                let text = level_text(st.editor.document(), img.id(), guide.id());
                if level.text() != text {
                    level.set_text(&text);
                }
            }
            if let Some(entry) = row.first_child().and_downcast::<gtk::Entry>() {
                if entry.text() != guide.name() && !entry.has_focus() {
                    entry.set_text(guide.name());
                }
            }
        }
    }

    pub(crate) fn update_guide_controls(&self) {
        let panel = &self.inspector.guides;
        let states = {
            let st = self.state.borrow();
            match (st.active_image(), st.selection) {
                (Some(img), Some(Owner::Guide(id))) => img.guide(id).map(|guide| {
                    (
                        guide.orientation() == GuideOrientation::Horizontal,
                        img.ground() == Some(id),
                    )
                }),
                _ => None,
            }
        };
        panel.remove.set_visible(states.is_some());
        panel
            .ground
            .set_visible(states.is_some_and(|(horizontal, _)| horizontal));
        panel
            .ground
            .set_label(if states.is_some_and(|(_, ground)| ground) {
                "Quitar suelo"
            } else {
                "Marcar como suelo"
            });
    }
}
