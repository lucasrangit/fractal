use gtk::{gio, glib, prelude::*, subclass::prelude::*};

use crate::session::Member;

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[derive(Debug, Default, glib::Properties)]
    #[properties(wrapper_type = super::VoterList)]
    pub struct VoterList {
        /// The list of members currently typing.
        members: RefCell<Vec<Member>>,
        #[property(get = Self::n_items, explicit_notify)]
        #[allow(dead_code)]
        n_items: Cell<u32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for VoterList {
        const NAME: &'static str = "VoterList";
        type Type = super::VoterList;
        type Interfaces = (gio::ListModel,);
    }

    #[glib::derived_properties]
    impl ObjectImpl for VoterList {}

    impl ListModelImpl for VoterList {
        fn item_type(&self) -> glib::Type {
            Member::static_type()
        }

        fn n_items(&self) -> u32 {
            self.members.borrow().len() as u32
        }

        fn item(&self, position: u32) -> Option<glib::Object> {
            self.members
                .borrow()
                .get(position as usize)
                .map(|member| member.clone().upcast())
        }
    }

    impl VoterList {
        /// Update this list with the given list of typing members.
        pub(super) fn update(&self, new_members: Vec<Member>) {
            let (removed, added) = {
                let mut members = self.members.borrow_mut();
                let removed = members.len() as u32;
                let added = new_members.len() as u32;
                *members = new_members;
                (removed, added)
            };

            self.obj().items_changed(0, removed, added);
            self.obj().notify_n_items();
        }
    }
}

glib::wrapper! {
    /// List of members that are currently typing.
    pub struct VoterList(ObjectSubclass<imp::VoterList>)
        @implements gio::ListModel;
}

impl VoterList {
    /// Construct a new empty `VoterList`.
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Update with new list of voter members.
    pub(super) fn update(&self, new_members: Vec<Member>) {
        self.imp().update(new_members);
    }
}

impl Default for VoterList {
    fn default() -> Self {
        Self::new()
    }
}
