use std::collections::HashMap;

use adw::{prelude::*, subclass::prelude::*};
use gtk::{gio, glib, glib::clone};
use matrix_sdk_ui::timeline::PollState;
use ruma::{
    UserId,
    events::poll::{start::PollKind, unstable_start::UnstablePollAnswer},
};
use tracing::warn;

mod option_row;
mod poll_option;
mod voters_list;

use self::{option_row::OptionRow, poll_option::PollOption};
use super::ContentFormat;
use crate::{
    i18n::ngettext_f,
    session::{Member, Room, User},
};

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use glib::subclass::InitializingObject;

    use super::*;

    #[derive(Debug, Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(
        resource = "/org/gnome/Fractal/ui/session_view/room_history/message_row/poll/mod.ui"
    )]
    #[properties(wrapper_type = super::MessagePoll)]
    pub struct MessagePoll {
        #[template_child]
        options_listbox: TemplateChild<gtk::ListBox>,
        #[template_child]
        title_box: TemplateChild<gtk::Box>,
        #[property(get, set = Self::set_question, explicit_notify)]
        question: RefCell<Option<String>>,
        /// If the user can view the results of the poll before it ends or not.
        #[property(get, set = Self::set_disclosed, explicit_notify)]
        disclosed: Cell<bool>,
        /// The option number selected by the user, or -1 for no selected
        /// option.
        #[property(get, set = Self::set_selected_option, minimum = -1, explicit_notify)]
        selected_option: Cell<i32>,
        /// List of possible options poll for user to vote on.
        #[property(get = Self::options_owned)]
        options: OnceCell<gio::ListStore>,
        /// Number of votes cast across all options
        #[property(get, explicit_notify)]
        total_votes: Cell<u32>,
        /// Whether to display this poll message in a compact format.
        #[property(get)]
        compact: Cell<bool>,
        /// The room where the poll was sent.
        room: glib::WeakRef<Room>,
        /// The current poll state.
        state: RefCell<Option<PollState>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MessagePoll {
        const NAME: &'static str = "ContentMessagePoll";
        type Type = super::MessagePoll;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            Self::bind_template(klass);
            Self::bind_template_callbacks(klass);

            klass.install_property_action("option.vote", "selected_option");
        }

        fn instance_init(obj: &InitializingObject<Self>) {
            obj.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for MessagePoll {
        fn constructed(&self) {
            self.parent_constructed();

            self.options_listbox.bind_model(
                Some(self.options()),
                clone!(
                    #[weak(rename_to = imp)]
                    self,
                    #[upgrade_or_else]
                    || { adw::ActionRow::new().upcast() },
                    move |item| imp.create_option_row(item)
                ),
            );
        }
    }
    impl WidgetImpl for MessagePoll {}
    impl BoxImpl for MessagePoll {}

    #[gtk::template_callbacks]
    impl MessagePoll {
        /// Activate the inner check button when an option
        /// row is selected.
        #[template_callback]
        fn on_options_row_activated(&self, row: &gtk::ListBoxRow) {
            let option_row = row
                .downcast_ref::<OptionRow>()
                .expect("activated row must be an option row");

            option_row.activate_option_row();
        }

        /// Format total votes cast label.
        #[template_callback]
        fn format_votes_cast_label(&self, total_votes: u32) -> String {
            ngettext_f(
                // Translators: Do NOT translate the content between '{' and '}',
                // this is a variable name.
                "1 Vote Cast",
                "{total_votes} Votes Cast",
                total_votes,
                &[("total_votes", &total_votes.to_string())],
            )
        }

        /// The list of options on this poll.
        fn options(&self) -> &gio::ListStore {
            self.options.get_or_init(gio::ListStore::new::<PollOption>)
        }

        /// The owned list of options on this poll.
        fn options_owned(&self) -> gio::ListStore {
            self.options().clone()
        }

        /// Create a new option row for given `PollOption`.
        fn create_option_row(&self, item: &glib::Object) -> gtk::Widget {
            let option = item
                .downcast_ref::<PollOption>()
                .expect("options should only contain PollOptions");

            let row = OptionRow::new();
            let pos = self.options().find(item).expect("").cast_signed();

            row.set_poll_option(option.clone());
            row.set_action_name(Some("option.vote"));
            row.set_action_target_value(Some(&pos.to_variant()));
            row.set_disclosed(self.disclosed.get());

            let room = self
                .room
                .upgrade()
                .expect("Could not found room corresponding to poll to create poll row");
            let binding = self.state.borrow();
            let state = binding
                .as_ref()
                .expect("Could not found corresponding poll state to create poll row");

            // Set voter list if option is disclosed.
            if self.disclosed.get() {
                let option_id = option.id();
                if let Some(valid_option_id) = option_id {
                    let user_ids = state.results().votes[valid_option_id.as_str()].clone();
                    let members = user_ids
                        .into_iter()
                        .map(|user_id| {
                            let member = Member::new(
                                &room,
                                <&UserId>::try_from(user_id.as_str())
                                    .expect("user ID can not be created")
                                    .into(),
                            );

                            // Set selected option if one of the user IDs
                            // in the voters is the current user.
                            let u = member.clone().upcast::<User>();
                            if u.is_own_user() {
                                self.selected_option.set(pos);
                            }
                            member
                        })
                        .collect::<Vec<_>>();
                    row.voters().update(members);
                } else {
                    warn!("Could not find option ID while creating row");
                }
            }
            row.set_max_selections(self.total_votes.get());
            row.upcast()
        }

        /// Set the question in the title of the poll.
        fn set_question(&self, question: Option<String>) {
            if question == *self.question.borrow() {
                return;
            }

            self.question.replace(question);
            self.obj().notify_question();
        }

        /// Set if the poll is disclosed or not.
        fn set_disclosed(&self, disclosed: bool) {
            self.disclosed.set(disclosed);
            self.obj().notify_disclosed();
        }

        /// Set the user's selected option.
        fn set_selected_option(&self, selected_option: i32) {
            if self.selected_option.get() == selected_option {
                return;
            }

            self.selected_option.set(selected_option);
            self.obj().notify_selected_option();
        }

        /// Set the answers in poll.
        fn set_options(&self, answers: Vec<UnstablePollAnswer>) {
            self.options().remove_all();
            let new_options = answers
                .into_iter()
                .map(|data| PollOption::new(data.clone()))
                .collect::<Vec<_>>();
            self.options().extend_from_slice(&new_options);
        }

        /// Calculate and set the total votes
        /// across all options in the poll.
        fn set_total_votes(&self, answers: &HashMap<String, Vec<String>>) {
            let prev_total_votes = self.total_votes.get();
            self.total_votes.set(0);
            // Return early if the vote is not disclosed
            if !self.disclosed.get() {
                return;
            }

            for votes in answers.values() {
                self.total_votes
                    .set(self.total_votes.get() + votes.len() as u32);
            }

            if self.total_votes.get() != prev_total_votes {
                self.obj().notify_total_votes();
            }
        }

        /// Set the compact format of this poll message.
        fn set_compact(&self, compact: bool) {
            let obj = self.obj();
            self.compact.set(compact);

            obj.notify_compact();
        }

        pub(crate) fn set_poll(&self, state: PollState, room: &Room, format: ContentFormat) {
            let results = state.results();

            self.room.set(Some(room));
            self.state.replace(Some(state));

            // Reset selected option to none selected i.e. -1
            self.selected_option.set(-1);

            self.set_question(Some(results.question));
            self.set_disclosed(!matches!(results.kind, PollKind::Undisclosed));
            self.set_total_votes(&results.votes);

            // Display the winner + end date if the poll has been ended.
            match results.end_time {
                Some(end_time) => {
                    self.end_timestamp
                        .replace(Some(timestamp_to_date(end_time)));
                    self.obj().notify_end_timestamp();
                }
                _ => {}
            }

            let answers = results
                .answers
                .into_iter()
                .map(|answer| UnstablePollAnswer::new(answer.id, answer.text))
                .collect::<Vec<_>>();

            self.set_options(answers);

            self.set_compact(matches!(
                format,
                ContentFormat::Compact | ContentFormat::Ellipsized
            ));
        }
    }
}

glib::wrapper! {
    /// A widget displaying a poll
    pub struct MessagePoll(ObjectSubclass<imp::MessagePoll>)
        @extends gtk::Widget, gtk::Box,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl MessagePoll {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub(crate) fn set_poll(&self, state: PollState, room: &Room, format: ContentFormat) {
        self.imp().set_poll(state, room, format);
    }
}

impl Default for MessagePoll {
    fn default() -> Self {
        Self::new()
    }
}
