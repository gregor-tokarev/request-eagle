use gpui_kit::base::actions::Confirm;
use gpui_kit::component::{
    searchable_list::{SearchableListItem, SearchableVec},
    select::{Select, SelectEvent, SelectState},
    *,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use tab_ui::Environments;

use crate::main_view::TAB_BAR_HEIGHT;

pub(crate) struct CreateEnvironmentRequested;

#[derive(Clone, PartialEq)]
enum Choice {
    /// A global environment, or none.
    Environment(Option<SharedString>),
    Create,
}

#[derive(Clone)]
struct EnvironmentChoice {
    title: SharedString,
    choice: Choice,
}

impl EnvironmentChoice {
    fn label(&self, icon: IconName) -> Div {
        h_flex()
            .min_w_0()
            .gap_2()
            .child(Icon::new(icon).size_3p5().flex_none())
            .child(div().min_w_0().truncate().child(self.title.clone()))
    }
}

impl SearchableListItem for EnvironmentChoice {
    type Value = Choice;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn display_title(&self) -> Option<AnyElement> {
        let icon = if matches!(self.choice, Choice::Environment(Some(_))) {
            IconName::CircleCheck
        } else {
            IconName::Globe
        };
        Some(self.label(icon).into_any_element())
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.label(if self.choice == Choice::Create {
            IconName::Plus
        } else {
            IconName::Globe
        })
    }

    fn value(&self) -> &Self::Value {
        &self.choice
    }

    /// Creating stays available whatever the search.
    fn matches(&self, query: &str) -> bool {
        self.choice == Choice::Create || self.title.to_lowercase().contains(&query.to_lowercase())
    }
}

type ChoiceState = SelectState<SearchableVec<EnvironmentChoice>>;

/// Chooses the global environment requests use, next to the tab strip.
/// Creating an environment is the menu's last item: choosing an item is what
/// closes the menu, and a footer button would leave it open.
pub(crate) struct EnvironmentPicker {
    environments: Entity<Environments>,
    state: Entity<ChoiceState>,
    /// The names in the menu, so unrelated changes leave an open menu alone.
    names: Option<Vec<SharedString>>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<CreateEnvironmentRequested> for EnvironmentPicker {}

impl EnvironmentPicker {
    pub(crate) fn new(
        environments: Entity<Environments>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)
        });

        let environments_subscription =
            cx.observe_in(&environments, window, |this, _, window, cx| {
                this.refresh(window, cx);
            });
        let selection_subscription = cx.subscribe_in(
            &state,
            window,
            |this, state, event: &SelectEvent<SearchableVec<EnvironmentChoice>>, window, cx| {
                match event {
                    SelectEvent::Confirm(Some(Choice::Create)) => {
                        // Keep showing the active environment, not the command.
                        let active =
                            Choice::Environment(this.environments.read(cx).active().cloned());
                        state.update(cx, |state, cx| {
                            state.set_selected_value(&active, window, cx)
                        });
                        cx.emit(CreateEnvironmentRequested);
                    }
                    SelectEvent::Confirm(Some(Choice::Environment(name))) => {
                        let name = name.clone();
                        this.environments
                            .update(cx, |environments, cx| environments.set_active(name, cx));
                    }
                    SelectEvent::Confirm(None) => {}
                }
            },
        );

        let mut picker = Self {
            environments,
            state,
            names: None,
            _subscriptions: [environments_subscription, selection_subscription],
        };
        picker.refresh(window, cx);

        picker
    }

    /// Sync the menu with the stored environments. Replacing the items or the
    /// selection while the menu handles its own choice leaves it stuck open,
    /// so only change what differs.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let environments = self.environments.read(cx);
        let active = Choice::Environment(environments.active().cloned());
        let names = environments.names().to_vec();

        if self.names.as_ref() != Some(&names) {
            let choices = std::iter::once(EnvironmentChoice {
                title: "No environment".into(),
                choice: Choice::Environment(None),
            })
            .chain(names.iter().map(|name| EnvironmentChoice {
                title: name.clone(),
                choice: Choice::Environment(Some(name.clone())),
            }))
            .chain(std::iter::once(EnvironmentChoice {
                title: "Create new environment".into(),
                choice: Choice::Create,
            }))
            .collect::<Vec<_>>();

            self.state.update(cx, |state, cx| {
                state.set_items(SearchableVec::new(choices), window, cx);
                state.set_selected_value(&active, window, cx);
            });
            self.names = Some(names);
        } else if self.state.read(cx).selected_value() != Some(&active) {
            self.state.update(cx, |state, cx| {
                state.set_selected_value(&active, window, cx)
            });
        }

        cx.notify();
    }

    /// Open the menu the way Enter opens it on the focused picker.
    pub(crate) fn open(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
        window.dispatch_action(Confirm { secondary: false }.boxed_clone(), cx);
    }
}

impl Render for EnvironmentPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The picker is a flush section at the end of the tab bar, so focus
        // and the open menu show as its background rather than a ring.
        let active = self
            .state
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx);

        // The select does not stretch to its container, so it takes the tab
        // bar's height less the bar's bottom border.
        let height = TAB_BAR_HEIGHT.to_pixels(window.rem_size()) - px(1.);

        div()
            .debug_selector(|| "environment-picker".into())
            .flex_none()
            .w(rems(12.))
            .max_w(relative(0.30))
            .h_full()
            .border_l_1()
            .border_color(cx.theme().border)
            .when(active, |this| this.bg(cx.theme().secondary_hover))
            .hover(|this| this.bg(cx.theme().secondary_hover))
            .child(
                Select::new(&self.state)
                    .small()
                    .appearance(false)
                    .h(height)
                    .px_3()
                    .accessibility_label("Active environment")
                    .menu_width(rems(14.))
                    .search_placeholder("Search"),
            )
    }
}
