use adw::{prelude::*, subclass::prelude::*};
use gtk::glib;
use tracing::debug;

use crate::{
    Window,
    components::{Avatar, LoadingButton, confirm_leave_room_dialog},
    gettext,
    i18n::ngettext_f,
    session::{JoinRuleValue, Room, Session, TargetRoomCategory},
    session_view::room_details::{InitialView, RoomDetails, SubpageName},
    toast,
};

mod imp {
    use std::cell::RefCell;

    use glib::subclass::InitializingObject;

    use super::*;

    #[derive(Debug, Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(resource = "/org/gnome/Fractal/ui/session_view/space/mod.ui")]
    #[properties(wrapper_type = super::ContentSpace)]
    pub struct ContentSpace {
        /// The current session.
        #[property(get, set = Self::set_session, explicit_notify, nullable)]
        session: glib::WeakRef<Session>,
        #[template_child]
        pub(super) header_bar: TemplateChild<adw::HeaderBar>,
        #[template_child]
        avatar: TemplateChild<Avatar>,
        #[template_child]
        room_alias: TemplateChild<gtk::Label>,
        #[template_child]
        room_topic: TemplateChild<gtk::Label>,
        #[template_child]
        room_members_box: TemplateChild<gtk::Box>,
        #[template_child]
        room_members_count: TemplateChild<gtk::Label>,
        /// The room currently displayed.
        #[property(get, set = Self::set_room, explicit_notify, nullable)]
        room: RefCell<Option<Room>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ContentSpace {
        const NAME: &'static str = "ContentSpace";
        type Type = super::ContentSpace;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            Self::bind_template(klass);
            Self::bind_template_callbacks(klass);

            klass.set_accessible_role(gtk::AccessibleRole::Group);

            klass.install_action_async("space.leave", None, |obj, _, _| async move {
                obj.imp().leave().await;
            });
            klass.install_action_async("space.join", None, |obj, _, _| async move {
                obj.imp().join().await;
            });
            klass.install_action_async("space.forget", None, |obj, _, _| async move {
                obj.imp().forget().await;
            });

            klass.install_action("space.details", None, |obj, _, _| {
                obj.imp().open_room_details(InitialView::None);
            });
            klass.install_action("space.invite-members", None, |obj, _, _| {
                obj.imp()
                    .open_room_details(InitialView::Subpage(SubpageName::Invite));
            });
        }

        fn instance_init(obj: &InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for ContentSpace {}

    impl WidgetImpl for ContentSpace {}
    impl BinImpl for ContentSpace {}

    #[gtk::template_callbacks]
    impl ContentSpace {
        /// Set the room currently displayed.
        fn set_room(&self, room: Option<Room>) {
            if *self.room.borrow() == room {
                return;
            }
            let Some(room) = room else {
                return;
            };

            let members_count = room.joined_members_count();
            self.room_members_count
                .set_label(&members_count.to_string());

            // FIXME: Set the window title & make it accessible
            // self.XXX.update_property(&[gtk::accessible::Property::Label(&XXX)]);

            let members_tooltip = ngettext_f(
                // Translators: Do NOT translate the content between '{' and '}',
                // this is a variable name.
                "1 member",
                "{n} members",
                members_count.try_into().unwrap(), /* FIXME: This isn't needed in room_preview.rs, so why's it needed here? */
                &[("n", &members_count.to_string())],
            );
            self.room_members_box
                .set_tooltip_text(Some(&members_tooltip));

            self.room.replace(Some(room));

            self.obj().notify_room();
        }

        /// Set the current session.
        fn set_session(&self, session: Option<&Session>) {
            if session == self.session.upgrade().as_ref() {
                return;
            }
            let obj = self.obj();

            self.session.set(session);
            obj.notify_session();
        }

        /// Leave the room.
        async fn leave(&self) {
            let Some(ref room) = *self.room.borrow() else {
                return;
            };

            if confirm_leave_room_dialog(&room, &*self.obj())
                .await
                .is_none()
            {
                return;
            }

            if room
                .change_category(TargetRoomCategory::Left)
                .await
                .is_err()
            {
                toast!(
                    self.obj(),
                    gettext(
                        // Translators: Do NOT translate the content between '{' and '}', this is a variable name.
                        "Could not leave {room}",
                    ),
                    @room,
                );
            }
        }

        /// Join the room.
        async fn join(&self) {
            let Some(ref room) = *self.room.borrow() else {
                return;
            };

            if room
                .change_category(TargetRoomCategory::Normal)
                .await
                .is_err()
            {
                toast!(
                    self.obj(),
                    gettext(
                        // Translators: Do NOT translate the content between '{' and '}', this is a
                        // variable name.
                        "Could not join {room}",
                    ),
                    @room,
                );
            }
        }

        /// Forget the room.
        async fn forget(&self) {
            let Some(ref room) = *self.room.borrow() else {
                return;
            };

            if room.forget().await.is_err() {
                toast!(
                    self.obj(),
                    // Translators: Do NOT translate the content between '{' and '}', this is a variable name.
                    gettext("Could not forget {room}"),
                    @room,
                );
            }
        }

        // Update the invite action according to the current state.
        fn update_invite_action(&self) {
            let Some(ref room) = *self.room.borrow() else {
                return;
            };

            // Enable the invite action when we can invite but it is not a direct room.
            let can_invite = room.permissions().can_invite();

            self.obj()
                .action_set_enabled("space.invite-members", can_invite);
        }

        /// Opens the room details with the given initial view.
        fn open_room_details(&self, initial_view: InitialView) {
            let Some(ref room) = *self.room.borrow() else {
                return;
            };

            let window = RoomDetails::new(self.obj().root().and_downcast_ref(), room, initial_view);

            window.present();
        }
    }
}

glib::wrapper! {
    /// A view displaying the selected content in the sidebar.
    pub struct ContentSpace(ObjectSubclass<imp::ContentSpace>)
        @extends gtk::Widget, adw::Bin,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ContentSpace {
    pub fn new(session: &Session) -> Self {
        glib::Object::builder().property("session", session).build()
    }

    /// The header bar of the explorer.
    pub(crate) fn header_bar(&self) -> &adw::HeaderBar {
        &self.imp().header_bar
    }
}
