use freya::prelude::*;
use oneclient_core::servers::TextureKind;

use crate::components::{
    Button, Icon, IconType, OVERLAY_BASE_LEVEL, OverlayPopup, ScrollArea, Segment,
    SegmentedControl, TextInput, centered_spinner,
};
use crate::hooks::{IconTexture, query_error, settled_or_loading, use_icon_textures};
use crate::i18n::t;
use crate::servers;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{border_all_color, centered_note};

const TILE: f32 = 56.;
const TEXTURE: f32 = 40.;
const GAP: f32 = 6.;

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Items,
    Blocks,
}

impl Filter {
    fn keeps(self, kind: TextureKind) -> bool {
        match self {
            Filter::All => true,
            Filter::Items => kind == TextureKind::Item,
            Filter::Blocks => kind == TextureKind::Block,
        }
    }
}

// Texture names are ids like "oak_leaves", this is close enough to the in-game name
fn pretty(name: &str) -> String {
    name.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn matches(texture: &IconTexture, needle: &str) -> bool {
    needle.is_empty()
        || texture.name.contains(needle)
        || pretty(&texture.name).to_lowercase().contains(needle)
}

#[derive(PartialEq)]
pub struct IconPicker {
    pub server_id: String,
    pub mc_version: String,
    pub on_close: EventHandler<()>,
}

impl Component for IconPicker {
    fn render(&self) -> impl IntoElement {
        let query = use_icon_textures(self.mc_version.clone());
        let search = use_state(String::new);
        let filter = use_state(|| Filter::All);
        let hovered = use_state(|| None::<String>);

        let needle = search.read().trim().to_lowercase().replace(' ', "_");
        let chosen = *filter.read();
        let textures = settled_or_loading(&query);
        let shown: Vec<IconTexture> = textures
            .iter()
            .flatten()
            .filter(|texture| chosen.keeps(texture.kind) && matches(texture, &needle))
            .cloned()
            .collect();

        let body = match (&textures, query_error(&query)) {
            (None, Some(err)) => centered_note(&format!(
                "{}: {err}",
                t("oneclient.servers.settings.motd.picker.failed")
            )),
            (None, None) => centered_spinner(t("oneclient.servers.settings.motd.picker.loading")),
            (Some(_), _) if shown.is_empty() => {
                centered_note(t("oneclient.servers.settings.motd.picker.empty"))
            }
            (Some(_), _) => {
                let id = self.server_id.clone();
                let on_close = self.on_close.clone();
                ScrollArea::new()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .scrollbar_gutter(true)
                    .lazy_grid(shown.len(), TILE, GAP, TILE, usize::MAX, move |i| {
                        let texture = shown[i].clone();
                        let id = id.clone();
                        let on_close = on_close.clone();
                        let png = texture.bytes.to_vec();
                        TextureTile {
                            texture,
                            hovered,
                            on_pick: EventHandler::new(move |()| {
                                servers::set_icon_texture(id.clone(), png.clone());
                                on_close.call(());
                            }),
                        }
                        .into_element()
                    })
                    .into_element()
            }
        };

        let on_close = self.on_close.clone();
        let close = self.on_close.clone();
        let hint = hovered.read().as_deref().map_or_else(
            || t("oneclient.servers.settings.motd.picker.hint").to_string(),
            pretty,
        );

        OverlayPopup::new()
            .overlay_level(OVERLAY_BASE_LEVEL + 3)
            .on_close(move |_| on_close.call(()))
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(640.))
                            .height(Size::window_percent(80.))
                            .max_width(Size::window_percent(90.))
                            .content(Content::Flex)
                            .spacing(14.)
                            .padding(Gaps::new_all(20.))
                            .corner_radius(rounded(14.))
                            .background(colors::card())
                            .border(border_all_color(1., colors::component_border()))
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .content(Content::Flex)
                                    .cross_align(Alignment::Center)
                                    .spacing(12.)
                                    .child(
                                        label()
                                            .text(t("oneclient.servers.settings.motd.picker.title"))
                                            .width(Size::flex(1.0))
                                            .font_size(text_size(18.))
                                            .font_weight(FontWeight::SEMI_BOLD)
                                            .color(colors::fg_primary()),
                                    )
                                    .child(
                                        Button::new()
                                            .ghost()
                                            .small()
                                            .on_press(move |_| close.call(()))
                                            .child(Icon::new(IconType::XClose).size(12.)),
                                    ),
                            )
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .content(Content::Flex)
                                    .cross_align(Alignment::Center)
                                    .spacing(10.)
                                    .child(
                                        TextInput::new(search)
                                            .width(Size::flex(1.0))
                                            .placeholder(t(
                                                "oneclient.servers.settings.motd.picker.search",
                                            ))
                                            .leading(
                                                Icon::new(IconType::SearchMd)
                                                    .size(16.)
                                                    .color(colors::fg_secondary())
                                                    .into_element(),
                                            ),
                                    )
                                    .child(
                                        SegmentedControl::new(filter)
                                            .height(32.)
                                            .segment(Segment::new(Filter::All).label(t(
                                                "oneclient.servers.settings.motd.picker.all",
                                            )))
                                            .segment(Segment::new(Filter::Items).label(t(
                                                "oneclient.servers.settings.motd.picker.items",
                                            )))
                                            .segment(Segment::new(Filter::Blocks).label(t(
                                                "oneclient.servers.settings.motd.picker.blocks",
                                            ))),
                                    ),
                            )
                            .child(body)
                            .child(
                                label()
                                    .text(hint)
                                    .max_lines(1)
                                    .font_size(text_size(12.))
                                    .color(colors::fg_secondary()),
                            ),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct TextureTile {
    texture: IconTexture,
    hovered: State<Option<String>>,
    on_pick: EventHandler<()>,
}

impl Component for TextureTile {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let mut hovered = self.hovered;
        let on_pick = self.on_pick.clone();
        let (enter, leave) = (self.texture.name.clone(), self.texture.name.clone());

        rect()
            .center()
            .width(Size::px(TILE))
            .height(Size::px(TILE))
            .corner_radius(rounded(8.))
            .background(if *hovering.read() {
                colors::component_bg_hover()
            } else {
                colors::component_bg()
            })
            .cursor(CursorIcon::Pointer)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(pretty(&self.texture.name))
            .on_pointer_enter(move |_| {
                hovering.set(true);
                hovered.set(Some(enter.clone()));
            })
            .on_pointer_leave(move |_| {
                hovering.set(false);
                // Moving between tiles can enter the next before leaving this one
                if hovered.peek().as_deref() == Some(leave.as_str()) {
                    hovered.set(None);
                }
            })
            .on_press(move |_| on_pick.call(()))
            .child(
                ImageViewer::new((self.texture.key.clone(), self.texture.bytes.clone()))
                    .width(Size::px(TEXTURE))
                    .height(Size::px(TEXTURE))
                    .sampling_mode(SamplingMode::Nearest),
            )
    }

    fn render_key(&self) -> DiffKey {
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&self.texture.key, &mut hasher);
        DiffKey::U64(std::hash::Hasher::finish(&hasher))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_names_read_like_items() {
        assert_eq!(pretty("diamond_sword"), "Diamond Sword");
        assert_eq!(pretty("grass_block_top"), "Grass Block Top");
    }
}
