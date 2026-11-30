use super::{Compositor, Scene};
use crate::render_pipeline::draw::{
    BlendMode, ClipRect, ColorFilter, DrawCommand, DrawList, LayerCommandKind, TextureId,
    TextureInfo, TextureProvider,
};
use asb_interpreter::event::{SliderAxis, SliderCommand};
use glam::{Affine2, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Slider {
    pub(super) command: SliderCommand,
    fraction: f32,
}

pub(super) struct SliderCapture {
    id: String,
    last_axis: Option<f32>,
}

#[derive(Default)]
pub(crate) struct SliderInput {
    pub consumed: bool,
    pub moved: bool,
    pub variable: Option<(String, i64)>,
}

impl Slider {
    fn range(&self) -> f64 {
        (i64::from(self.command.max) - i64::from(self.command.min)) as f64
    }

    fn axis(&self) -> usize {
        usize::from(self.command.axis == SliderAxis::Vertical)
    }

    fn origin(&self) -> Vec2 {
        Vec2::new(self.command.x, self.command.y)
    }

    fn textures(
        &self,
        provider: &mut dyn TextureProvider,
    ) -> Option<[(TextureId, TextureInfo); 2]> {
        Some([
            provider.resolve(&self.command.background)?,
            provider.resolve(&self.command.controller)?,
        ])
    }

    fn dimensions(&self, provider: &mut dyn TextureProvider) -> Option<[Vec2; 2]> {
        Some(self.textures(provider)?.map(|(_, info)| size(info)))
    }
}

fn size(info: TextureInfo) -> Vec2 {
    Vec2::new(info.width as f32, info.height as f32)
}

impl Compositor {
    pub(crate) fn sync_dragged_slider(&mut self, source: &Compositor) {
        if let Some(capture) = &source.active_slider
            && let Some(source_slider) = source.scene.sliders.get(&capture.id)
            && let Some(slider) = self.scene.sliders.get_mut(&capture.id)
        {
            slider.fraction = source_slider.fraction;
        }
    }

    pub(crate) fn create_slider(&mut self, command: SliderCommand, initial: i64) {
        self.drop_slider_capture(&command.id);
        let mut slider = Slider {
            command,
            fraction: 0.0,
        };
        let range = slider.range();
        if range != 0.0 {
            slider.fraction =
                ((initial as f64 - f64::from(slider.command.min)) / range).clamp(0.0, 1.0) as f32;
        }
        self.scene.set_slider(slider.command.id.clone(), slider);
    }

    pub(crate) fn delete_ui(&mut self, id: &str) {
        self.drop_slider_capture(id);
        self.scene.remove_slider(id);
    }

    fn drop_slider_capture(&mut self, id: &str) {
        if self
            .active_slider
            .as_ref()
            .is_some_and(|capture| capture.id == id)
        {
            self.active_slider = None;
        }
    }

    pub(crate) fn slider_input(
        &mut self,
        provider: &mut dyn TextureProvider,
        pointer: [f32; 2],
        pressed: bool,
        down: bool,
    ) -> SliderInput {
        if !self.scene.root_props().is_visible() || !down {
            return SliderInput {
                consumed: self.active_slider.take().is_some(),
                ..Default::default()
            };
        }
        let pointer = Vec2::from_array(pointer) + Vec2::splat(0.5);
        if let Some(capture) = &mut self.active_slider {
            let mut update = SliderInput {
                consumed: true,
                ..Default::default()
            };
            let Some(slider) = self.scene.sliders.get_mut(&capture.id) else {
                return update;
            };
            let axis = slider.axis();
            let Some([background, controller]) = slider.dimensions(provider) else {
                return update;
            };
            let local = pointer[axis] - slider.origin()[axis] - controller[axis] * 0.5;
            if capture.last_axis.replace(local) == Some(local) {
                return update;
            }
            let travel = background[axis] - controller[axis];
            if travel <= 0.0 || slider.range() == 0.0 {
                return update;
            }
            let offset = local.clamp(0.0, travel);
            let next = offset / travel;
            update.moved = next != slider.fraction;
            slider.fraction = next;
            if !slider.command.variable.is_empty() {
                // The native callback receives the range-relative integer offset.
                let value = if offset == travel {
                    slider.range() as i64
                } else {
                    (offset * slider.range() as f32 / travel) as i64
                };
                update.variable = Some((slider.command.variable.clone(), value));
            }
            return update;
        }
        if pressed {
            for (id, slider) in self.scene.sliders.iter().rev() {
                let Some([background, controller]) = slider.dimensions(provider) else {
                    continue;
                };
                let axis = slider.axis();
                let mut local = pointer - slider.origin();
                local[axis] -= controller[axis] * 0.5;
                if local.cmpge(Vec2::ZERO).all() && local.cmple(background).all() {
                    self.active_slider = Some(SliderCapture {
                        id: id.clone(),
                        last_axis: None,
                    });
                    return SliderInput {
                        consumed: true,
                        ..Default::default()
                    };
                }
            }
        }
        SliderInput::default()
    }
}

pub(super) fn draw_sliders(
    scene: &Scene,
    provider: &mut dyn TextureProvider,
    frame: &mut DrawList,
    keys: bool,
) {
    for (id, slider) in &scene.sliders {
        let Some([background, controller]) = slider.textures(provider) else {
            continue;
        };
        let axis = slider.axis();
        let origin = slider.origin();
        let mut offset = Vec2::ZERO;
        offset[axis] =
            (size(background.1)[axis] - size(controller.1)[axis]).max(0.0) * slider.fraction;
        for (ordinal, ((texture, info), position)) in
            [(background, origin), (controller, origin + offset)]
                .into_iter()
                .enumerate()
        {
            let command = DrawCommand {
                texture,
                size: info,
                transform: Affine2::from_translation(position),
                opacity: 1.0,
                blend: BlendMode::Alpha,
                color: ColorFilter::default(),
                clip: ClipRect::full(info),
                clip_bounds: None,
                shader: None,
                mesh: None,
                stencil: None,
                native_emote: None,
                recovered_packet: None,
            };
            if keys {
                frame.push_layer(id, LayerCommandKind::Slider, ordinal, command);
            } else {
                frame.push(command);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compositor::build::build_frame;
    use asb_interpreter::event::{Event, LayerEvent};

    struct SliderTextures;

    impl TextureProvider for SliderTextures {
        fn resolve(&mut self, name: &str) -> Option<(TextureId, TextureInfo)> {
            let (id, side) = match name {
                "bar.png" => (1, 108),
                "thumb.png" => (2, 8),
                _ => return None,
            };
            Some((
                TextureId(id),
                TextureInfo {
                    width: side,
                    height: side,
                },
            ))
        }

        fn upload_rgba(
            &mut self,
            _: &str,
            _: u32,
            _: u32,
            _: &[u8],
        ) -> Option<(TextureId, TextureInfo)> {
            None
        }
    }

    fn widget(axis: SliderAxis) -> SliderCommand {
        SliderCommand {
            id: "volume".into(),
            x: 10.0,
            y: 20.0,
            axis,
            background: "bar.png".into(),
            controller: "thumb.png".into(),
            variable: "t.volume".into(),
            min: 10,
            max: 110,
        }
    }

    #[test]
    fn slider_draws_from_the_initial_value_and_writes_native_offsets_during_drag() {
        for (axis, initial_thumb, start, midway, end) in [
            (
                SliderAxis::Horizontal,
                [30.0, 20.0],
                [18.0, 25.0],
                [83.5, 25.0],
                [250.0, 180.0],
            ),
            (
                SliderAxis::Vertical,
                [10.0, 40.0],
                [15.0, 28.0],
                [15.0, 93.5],
                [250.0, 180.0],
            ),
        ] {
            let mut compositor = Compositor::new();
            compositor.create_slider(widget(axis), 30);
            let mut textures = SliderTextures;
            let frame = build_frame(compositor.scene(), 0, &mut textures, None);
            assert_eq!(frame.commands.len(), 2);
            assert_eq!(
                frame.commands[0].transform.translation.to_array(),
                [10.0, 20.0]
            );
            assert_eq!(
                frame.commands[1].transform.translation.to_array(),
                initial_thumb
            );

            let press = compositor.slider_input(&mut textures, start, true, true);
            assert!(press.consumed && press.variable.is_none());
            let middle = compositor.slider_input(&mut textures, midway, false, true);
            assert!(middle.moved);
            assert_eq!(middle.variable, Some(("t.volume".into(), 70)));
            assert!(
                compositor
                    .slider_input(&mut textures, midway, false, true)
                    .variable
                    .is_none()
            );
            assert_eq!(
                compositor
                    .slider_input(&mut textures, end, false, true)
                    .variable,
                Some(("t.volume".into(), 100)),
            );
            assert!(
                compositor
                    .slider_input(&mut textures, end, false, false)
                    .consumed
            );
            assert!(
                !compositor
                    .slider_input(&mut textures, midway, false, true)
                    .consumed
            );
        }
    }

    #[test]
    fn slider_restore_and_uidel_keep_widgets_separate_from_layers() {
        let mut compositor = Compositor::new();
        let command = widget(SliderAxis::Horizontal);
        compositor.apply_event(&Event::Layer(LayerEvent::Create {
            id: command.id.clone(),
            file: "thumb.png".into(),
        }));
        compositor.apply_event(&Event::Layer(LayerEvent::SetProperties {
            id: command.id.clone(),
            properties: std::collections::HashMap::from([("visible".into(), "0".into())]),
        }));
        assert!(compositor.scene().hidden_image_files().contains("thumb.png"));
        compositor.create_slider(command.clone(), 30);
        assert!(compositor.scene().collect_files().contains("thumb.png"));
        assert!(!compositor.scene().hidden_image_files().contains("thumb.png"));
        let saved = serde_json::to_string(&compositor.scene_snapshot()).unwrap();
        let mut textures = SliderTextures;
        assert!(
            compositor
                .slider_input(&mut textures, [17.0, 24.0], true, true)
                .consumed
        );

        compositor.restore_scene(serde_json::from_str(&saved).unwrap());
        assert!(
            !compositor
                .slider_input(&mut textures, [40.0, 24.0], false, true)
                .consumed
        );
        assert!(
            compositor
                .slider_input(&mut textures, [17.0, 24.0], true, true)
                .consumed
        );
        compositor.create_slider(command.clone(), 60);
        assert!(
            !compositor
                .slider_input(&mut textures, [40.0, 24.0], false, true)
                .consumed
        );
        compositor.delete_ui(&command.id);
        assert!(compositor.scene().get(&command.id).is_some());
        assert!(!compositor.scene().collect_files().contains("bar.png"));
        assert!(compositor.scene().hidden_image_files().contains("thumb.png"));
        assert!(
            !compositor
                .slider_input(&mut textures, [17.0, 24.0], true, true)
                .consumed
        );
    }
}
