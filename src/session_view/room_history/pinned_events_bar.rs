use std::collections::HashMap;

use adw::{prelude::*, subclass::prelude::*};
use gettextrs::gettext;
use gtk::{glib, glib::clone};
use matrix_sdk::deserialized_responses::TimelineEvent;
use matrix_sdk_ui::timeline::TimelineEventItemId;
use ruma::{
    OwnedEventId,
    events::{AnyMessageLikeEventContent, AnySyncTimelineEvent, room::message::MessageType},
};
use tracing::error;

use crate::{prelude::*, session::Room, spawn, spawn_tokio, utils::BoundObjectWeakRef};

mod imp {
    use std::cell::{Cell, RefCell};

    use glib::subclass::InitializingObject;

    use super::*;

    #[derive(Debug, Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(resource = "/org/gnome/Fractal/ui/session_view/room_history/pinned_events_bar.ui")]
    #[properties(wrapper_type = super::PinnedEventsBar)]
    pub struct PinnedEventsBar {
        #[template_child]
        revealer: TemplateChild<gtk::Revealer>,
        #[template_child]
        label: TemplateChild<gtk::Label>,
        #[template_child]
        position_label: TemplateChild<gtk::Label>,
        #[template_child]
        prev_btn: TemplateChild<gtk::Button>,
        #[template_child]
        next_btn: TemplateChild<gtk::Button>,
        /// The room presented by this bar.
        #[property(get, set = Self::set_room, explicit_notify, nullable)]
        room: BoundObjectWeakRef<Room>,
        pinned_handler: RefCell<Option<glib::SignalHandlerId>>,
        /// Current cycling index into pinned events.
        current_index: Cell<usize>,
        /// Cached pinned event IDs (local copy from Room).
        pinned_ids: RefCell<Vec<OwnedEventId>>,
        /// Cached preview text per event ID, to avoid re-fetching.
        preview_cache: RefCell<HashMap<OwnedEventId, String>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PinnedEventsBar {
        const NAME: &'static str = "ContentPinnedEventsBar";
        type Type = super::PinnedEventsBar;
        type ParentType = adw::Bin;

        fn class_init(klass: &mut Self::Class) {
            Self::bind_template(klass);
            Self::bind_template_callbacks(klass);

            klass.set_css_name("infobar");
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }

        fn instance_init(obj: &InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for PinnedEventsBar {
        fn dispose(&self) {
            if let Some(room) = self.room.obj()
                && let Some(handler) = self.pinned_handler.take()
            {
                room.disconnect(handler);
            }
        }
    }

    impl WidgetImpl for PinnedEventsBar {}
    impl BinImpl for PinnedEventsBar {}

    #[gtk::template_callbacks]
    impl PinnedEventsBar {
        /// Set the room presented by this bar.
        fn set_room(&self, room: Option<&Room>) {
            let prev_room = self.room.obj();

            if prev_room.as_ref() == room {
                return;
            }

            if let Some(room) = prev_room
                && let Some(handler) = self.pinned_handler.take()
            {
                room.disconnect(handler);
            }
            self.room.disconnect_signals();

            if let Some(room) = room {
                let pinned_handler = room.connect_pinned_events_changed(clone!(
                    #[weak(rename_to = imp)]
                    self,
                    move |_| {
                        imp.update_bar();
                    }
                ));
                self.pinned_handler.replace(Some(pinned_handler));

                self.room.set(room, vec![]);
            }

            // Reset state when the room changes.
            self.current_index.set(0);
            self.pinned_ids.borrow_mut().clear();
            self.preview_cache.borrow_mut().clear();

            self.update_bar();
            self.obj().notify_room();
        }

        /// Update the bar for the current pinned events state.
        fn update_bar(&self) {
            let Some(room) = self.room.obj() else {
                self.revealer.set_reveal_child(false);
                return;
            };

            let pinned_ids = room.pinned_event_ids();
            let count = pinned_ids.len();

            if count == 0 {
                self.revealer.set_reveal_child(false);
                self.pinned_ids.borrow_mut().clear();
                return;
            }

            // Clamp current_index to valid range.
            let idx = self.current_index.get().min(count - 1);
            self.current_index.set(idx);
            *self.pinned_ids.borrow_mut() = pinned_ids;

            // Show nav buttons only when there are multiple pinned messages.
            let show_nav = count > 1;
            self.prev_btn.set_visible(show_nav);
            self.next_btn.set_visible(show_nav);

            self.revealer.set_reveal_child(true);
            self.update_display();
        }

        /// Update the position label and trigger a preview fetch.
        fn update_display(&self) {
            let count = self.pinned_ids.borrow().len();
            if count == 0 {
                return;
            }
            let idx = self.current_index.get();
            self.position_label
                .set_text(&format!("{}/{count}", idx + 1));

            spawn!(clone!(
                #[weak(rename_to = imp)]
                self,
                async move {
                    imp.fetch_and_show_preview().await;
                }
            ));
        }

        /// Fetch and display the preview text for the current pinned event.
        async fn fetch_and_show_preview(&self) {
            let (event_id, capture_index) = {
                let pinned_ids = self.pinned_ids.borrow();
                let idx = self.current_index.get();
                let Some(event_id) = pinned_ids.get(idx).cloned() else {
                    return;
                };
                (event_id, idx)
            };

            // Check cache first.
            if let Some(text) = self.preview_cache.borrow().get(&event_id).cloned() {
                if self.current_index.get() == capture_index {
                    self.label.set_text(&text);
                }
                return;
            }

            // Show fallback while loading.
            self.label.set_text(&gettext("Pinned message"));

            let Some(room) = self.room.obj() else {
                return;
            };
            let matrix_room = room.matrix_room().clone();
            let event_id_clone = event_id.clone();

            let handle = spawn_tokio!(async move {
                matrix_room.load_or_fetch_event(&event_id_clone, None).await
            });

            let event = match handle.await.expect("task was not aborted") {
                Ok(event) => event,
                Err(error) => {
                    error!("Could not fetch pinned event for preview: {error}");
                    return;
                }
            };

            let preview = preview_text_from_event(&event);
            self.preview_cache
                .borrow_mut()
                .insert(event_id, preview.clone());

            // Only update label if still showing the same event.
            if self.current_index.get() == capture_index {
                self.label.set_text(&preview);
            }
        }

        /// Handle a click on the preview area, scrolling to the pinned event.
        #[template_callback]
        fn handle_click(&self) {
            let pinned_ids = self.pinned_ids.borrow();
            let Some(event_id) = pinned_ids.get(self.current_index.get()) else {
                return;
            };
            if self
                .obj()
                .activate_action(
                    "room-history.scroll-to-event",
                    Some(&TimelineEventItemId::EventId(event_id.clone()).to_variant()),
                )
                .is_err()
            {
                error!("Could not activate `room-history.scroll-to-event` action");
            }
        }

        /// Cycle to the next pinned message.
        #[template_callback]
        fn show_next(&self) {
            let count = self.pinned_ids.borrow().len();
            if count == 0 {
                return;
            }
            self.current_index
                .set((self.current_index.get() + 1) % count);
            self.update_display();
            self.handle_click();
        }

        /// Cycle to the previous pinned message.
        #[template_callback]
        fn show_previous(&self) {
            let count = self.pinned_ids.borrow().len();
            if count == 0 {
                return;
            }
            self.current_index
                .set((self.current_index.get() + count - 1) % count);
            self.update_display();
            self.handle_click();
        }
    }
}

/// Extract a plain text preview from a fetched timeline event.
fn preview_text_from_event(event: &TimelineEvent) -> String {
    let Ok(sync_event) = event.raw().deserialize() else {
        return gettext("Pinned message");
    };

    let AnySyncTimelineEvent::MessageLike(message_event) = sync_event else {
        return gettext("Pinned message");
    };

    match message_event.original_content() {
        Some(AnyMessageLikeEventContent::RoomMessage(message)) => match message.msgtype {
            MessageType::Text(c) => c.body,
            MessageType::Notice(c) => c.body,
            MessageType::Emote(c) => c.body,
            MessageType::Image(_) => gettext("Image"),
            MessageType::File(_) => gettext("File"),
            MessageType::Audio(_) => gettext("Audio"),
            MessageType::Video(_) => gettext("Video"),
            MessageType::Location(_) => gettext("Location"),
            _ => gettext("Pinned message"),
        },
        Some(AnyMessageLikeEventContent::Sticker(_)) => gettext("Sticker"),
        _ => gettext("Pinned message"),
    }
}

glib::wrapper! {
    /// A bar showing pinned messages in a room with preview and navigation.
    pub struct PinnedEventsBar(ObjectSubclass<imp::PinnedEventsBar>)
        @extends gtk::Widget, adw::Bin,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PinnedEventsBar {
    pub fn new() -> Self {
        glib::Object::new()
    }
}
