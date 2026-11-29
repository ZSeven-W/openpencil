//! OpenPencil Motion Timeline and Slides/Deck panels built on
//! [`jian_kit::{TimelineView, Slider, Tabs, ScrollArea, Badge, Button, Separator}`].

use jian_kit::prelude::*;
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use op_editor_core::EditorState;

/// Motion timeline panel backed by [`jian_kit::TimelineView`] + [`Slider`] + [`Button`].
pub struct MotionTimelineKitPanel {
    pub theme: Theme,
    pub timeline: Entity<TimelineState>,
    pub playback_speed: Entity<SliderState>,
    pub playing: bool,
    pub added_keyframes: usize,
}

impl MotionTimelineKitPanel {
    /// Construct a motion timeline panel seeded with default OpenPencil animation tracks.
    pub fn from_editor(_state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let tracks = vec![
            TimelineTrack::new(
                "opacity",
                "Hero Opacity",
                vec![Keyframe::new(0.0, 0.0), Keyframe::new(600.0, 1.0)],
            ),
            TimelineTrack::new(
                "translate_y",
                "Card Offset Y",
                vec![Keyframe::new(150.0, 24.0), Keyframe::new(900.0, 0.0)],
            ),
        ];
        let timeline = cx.new_entity(|_| TimelineState::new(2_000.0, tracks));
        let playback_speed = cx.new_entity(|_| SliderState::new(1.0, 0.25, 2.0).with_step(0.25));
        Self {
            theme,
            timeline,
            playback_speed,
            playing: false,
            added_keyframes: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn add_keyframe_at_playhead(&mut self, cx: &mut Context<Self>) {
        self.added_keyframes += 1;
        let timeline = self.timeline.clone();
        cx.defer(move |_, ctx| {
            ctx.update_entity(&timeline, |st, tctx| {
                let t = st.playhead_ms;
                if let Some(first) = st.tracks.first_mut() {
                    first.keyframes.push(Keyframe::new(t, 0.5));
                }
                tctx.notify();
            });
        });
        cx.notify();
    }
}

impl Render for MotionTimelineKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let playhead = self.timeline.read(cx.app()).playhead_ms;
        let timecode = format!("{:.0} ms", playhead);
        let play_label = if self.playing { "Pause" } else { "Play" };
        let this_play = cx.entity();
        let this_kf = cx.entity();

        v_flex()
            .id("op-kit-motion-timeline-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("Motion Timeline Panel")
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap(gap)
                            .items_center()
                            .child(
                                text("Motion Timeline")
                                    .color(theme.text_primary)
                                    .size(theme.density.font_size() + 1.0)
                                    .weight(600),
                            )
                            .child(
                                Badge::new("op-kit-timeline-timecode", timecode)
                                    .variant(BadgeVariant::Accent)
                                    .theme(theme),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(6.0)
                            .items_center()
                            .child(
                                Button::new("op-kit-timeline-play", play_label)
                                    .primary()
                                    .size(ButtonSize::Sm)
                                    .theme(theme)
                                    .on_click(move |_, app| {
                                        this_play.update(app, |panel, pctx| {
                                            panel.playing = !panel.playing;
                                            pctx.notify();
                                        });
                                    }),
                            )
                            .child(
                                Button::new("op-kit-timeline-add-kf", "+ Keyframe")
                                    .secondary()
                                    .size(ButtonSize::Sm)
                                    .theme(theme)
                                    .on_click(move |_, app| {
                                        this_kf.update(app, |panel, pctx| {
                                            panel.add_keyframe_at_playhead(pctx);
                                        });
                                    }),
                            ),
                    ),
            )
            .child(Separator::horizontal("op-kit-timeline-sep").theme(theme))
            .child(
                TimelineView::new("op-kit-timeline-view", self.timeline.clone())
                    .height(140.0)
                    .theme(theme),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(gap)
                    .items_center()
                    .child(
                        text("Speed")
                            .color(theme.text_secondary)
                            .size(theme.density.font_size() - 1.0),
                    )
                    .child(
                        Slider::new(
                            "op-kit-timeline-speed",
                            "Playback Speed",
                            self.playback_speed.clone(),
                        )
                        .width(160.0)
                        .theme(theme),
                    ),
            )
    }
}

/// Summary card for a single presentation slide inside [`SlidesDeckKitPanel`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideDeckEntry {
    pub id: String,
    pub title: String,
}

/// Slides & presentation deck panel built on `jian-kit` `Tabs`, `ScrollArea`,
/// `Badge`, `Button`, and `Separator`.
pub struct SlidesDeckKitPanel {
    pub theme: Theme,
    pub tabs: Entity<TabsState>,
    pub slides: Vec<SlideDeckEntry>,
    pub active_slide: usize,
    pub scroll: Entity<ScrollAreaState>,
    pub present_clicks: usize,
}

impl SlidesDeckKitPanel {
    /// Construct a slides deck panel seeded from `state.doc.pages`.
    pub fn from_editor(state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut slides: Vec<SlideDeckEntry> = state
            .doc
            .pages
            .as_ref()
            .map(|pages| {
                pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| SlideDeckEntry {
                        id: p.id.clone(),
                        title: if p.name.is_empty() {
                            format!("Slide {}", i + 1)
                        } else {
                            p.name.clone()
                        },
                    })
                    .collect()
            })
            .unwrap_or_default();
        if slides.is_empty() {
            slides.push(SlideDeckEntry {
                id: "slide-1".to_owned(),
                title: "Title Slide".to_owned(),
            });
            slides.push(SlideDeckEntry {
                id: "slide-2".to_owned(),
                title: "Architecture Overview".to_owned(),
            });
        }
        let tabs = cx.new_entity(|_| {
            TabsState::new(vec![
                TabItem::new("slides", "Slides"),
                TabItem::new("notes", "Speaker Notes"),
            ])
        });
        let content_h = ((slides.len() as f32) * 44.0 + 16.0).max(160.0);
        let scroll = cx.new_entity(|_| {
            ScrollAreaState::new(Point2D::new(260.0, content_h), Point2D::new(260.0, 160.0))
        });
        Self {
            theme,
            tabs,
            slides,
            active_slide: 0,
            scroll,
            present_clicks: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn add_slide(&mut self, cx: &mut Context<Self>) {
        let n = self.slides.len() + 1;
        self.slides.push(SlideDeckEntry {
            id: format!("slide-{n}"),
            title: format!("Slide {n}"),
        });
        self.active_slide = self.slides.len() - 1;
        cx.notify();
    }
}

impl Render for SlidesDeckKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let this_add = cx.entity();
        let this_present = cx.entity();

        let mut list = v_flex().w_full().gap(6.0);
        for (idx, slide) in self.slides.iter().enumerate() {
            let active = idx == self.active_slide;
            list = list.child(
                h_flex()
                    .id(("op-kit-slide-row", idx))
                    .w_full()
                    .h(36.0)
                    .px(10.0)
                    .items_center()
                    .justify_between()
                    .bg(if active {
                        theme.surface_elevated
                    } else {
                        theme.surface
                    })
                    .border_1()
                    .border_color(if active { theme.accent } else { theme.border })
                    .rounded(theme.radius_md)
                    .child(
                        text(format!("{}. {}", idx + 1, slide.title))
                            .color(theme.text_primary)
                            .size(theme.density.font_size() - 1.0),
                    )
                    .when(active, |d| {
                        d.child(
                            Badge::new(("op-kit-slide-active", idx), "Active")
                                .variant(BadgeVariant::Accent)
                                .theme(theme),
                        )
                    }),
            );
        }

        v_flex()
            .id("op-kit-slides-deck-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("Slides Deck Panel")
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Slides")
                            .color(theme.text_primary)
                            .size(theme.density.font_size() + 1.0)
                            .weight(600),
                    )
                    .child(
                        Badge::new(
                            "op-kit-slides-count",
                            format!("{} slides", self.slides.len()),
                        )
                        .variant(BadgeVariant::Default)
                        .theme(theme),
                    ),
            )
            .child(Tabs::new("op-kit-slides-tabs", self.tabs.clone()).theme(theme))
            .child(Separator::horizontal("op-kit-slides-sep").theme(theme))
            .child(ScrollArea::new("op-kit-slides-scroll", self.scroll.clone(), list).theme(theme))
            .child(
                h_flex()
                    .w_full()
                    .gap(gap)
                    .justify_between()
                    .child(
                        Button::new("op-kit-slides-add", "Add Slide")
                            .secondary()
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_add.update(app, |panel, pctx| panel.add_slide(pctx));
                            }),
                    )
                    .child(
                        Button::new("op-kit-slides-present", "Present")
                            .primary()
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_present.update(app, |panel, pctx| {
                                    panel.present_clicks += 1;
                                    pctx.notify();
                                });
                            }),
                    ),
            )
    }
}
