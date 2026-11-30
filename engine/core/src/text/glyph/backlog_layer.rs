use super::*;

impl GlyphTextRenderer {
    pub(super) fn replay_bound_backlog(
        &mut self,
        provider: &mut dyn TextureProvider,
    ) -> Option<(String, Vec<DrawCommand>)> {
        let id = self.state.backlog.bound_layer_id()?.to_owned();
        let pages = self.state.backlog.displayed_pages();
        if pages.is_empty() {
            return None;
        }

        // Replay only displayed pages, sharing the glyph atlas with normal text.
        let scratch = FontState {
            default_font: self.state.default_font.clone(),
            layout: self.state.layout.clone(),
            ..FontState::new()
        };
        let live_state = std::mem::replace(&mut self.state, scratch);
        let live_measurements = std::mem::take(&mut self.measurement_versions);
        let live_commands = std::mem::take(&mut self.command_cache);
        #[cfg(feature = "gxm-text-epoch")]
        let live_epochs = (
            std::mem::take(&mut self.snapshot_revision),
            std::mem::take(&mut self.query_revision),
            self.outline_revision.take(),
        );
        let live_font = self.font.clone();
        let live_font_generation = self.font_generation;

        let mut page_ids = Vec::with_capacity(pages.len());
        for (index, page, top) in pages {
            let page_id = format!("backlog.{index}");
            self.switch_message_layer(Some(&page_id), false);
            if let Some(font) = &page.page_font {
                self.apply_font_settings(font);
            }
            if let Some(face) = self.active_font_face().map(str::to_owned) {
                self.select_cached_font(&face);
            }
            for tag in &page.tags {
                self.replay_backlog_tag(tag);
                if matches!(tag, BacklogTag::Font(_) | BacklogTag::FontInit)
                    && let Some(face) = self.active_font_face().map(str::to_owned)
                {
                    self.select_cached_font(&face);
                }
            }
            let layer = self.state.active_layer_mut();
            layer.left = 0.0;
            layer.top = top;
            page_ids.push(page_id);
        }
        let mut rendered = self.build_text_commands(provider);
        let commands = page_ids.iter().filter_map(|id| rendered.remove(id)).flatten().collect();

        self.state = live_state;
        self.measurement_versions = live_measurements;
        self.command_cache = live_commands;
        self.font = live_font;
        self.font_generation = live_font_generation;
        #[cfg(feature = "gxm-text-epoch")]
        {
            (self.snapshot_revision, self.query_revision, self.outline_revision) = live_epochs;
        }
        Some((id, commands))
    }
}
