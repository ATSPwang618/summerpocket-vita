use super::draw::{
    DrawCommand, DrawList, LayerShaderGroupKind, ShaderGroupKey, TextureId, TextureInfo,
};
use glam::{Affine2, Vec2};

pub(crate) struct LayerExport {
    pub frame: DrawList,
    pub width: u32,
    pub height: u32,
    pub rgb_only: bool,
}

impl LayerExport {
    /// Replay the selected intermediate surface's input from the submitted frame.
    pub(crate) fn from_submitted_frame(
        frame: &DrawList,
        id: &str,
        mode: u8,
        layer_revision: u64,
        sprite_source: impl Fn(TextureId) -> Option<(TextureInfo, [u32; 4])>,
    ) -> Option<Self> {
        let (index, group) = frame.shader_groups.iter().enumerate().find(|(_, group)| {
            matches!(&group.key, Some(ShaderGroupKey::Layer { layer_id, kind: LayerShaderGroupKind::Intermediate }) if layer_id == id)
        })?;
        let surface = group.surface?;
        if !matches!(surface.mode, 1 | 2)
            || surface.mode != mode
            || surface.layer_revision != layer_revision
            || !surface.world.is_finite()
            || surface.world.matrix2.determinant().abs() <= f32::EPSILON
        {
            return None;
        }

        let local = surface.world.inverse();
        let mut output = DrawList {
            commands: frame.commands.get(group.start..group.end)?.to_vec(),
            ..DrawList::new()
        };
        for command in &mut output.commands {
            transform_command(command, local);
        }

        let bounds = output
            .commands
            .iter()
            .filter_map(|command| {
                let Some((logical_size, [x, y, _, _])) = sprite_source(command.texture) else {
                    return command_bounds(command);
                };
                let transform = command.transform
                    * Affine2::from_translation(Vec2::new(-(x as f32), -(y as f32)));
                command_bounds_in(
                    command,
                    transform,
                    [logical_size.width as f32, logical_size.height as f32],
                )
            })
            .filter(|bounds| bounds[2] > 0.0 && bounds[3] > 0.0)
            .reduce(union)?;
        let area = match surface.crop {
            Some(crop) => crop,
            None => union(bounds, [0.0; 4]),
        };
        if !area.iter().all(|coordinate| coordinate.is_finite()) || area[2] <= 0.0 || area[3] <= 0.0
        {
            return None;
        }
        // Cancel subpixel noise from reconstructing local pixel edges from world coordinates.
        let tolerance =
            (8.0 * f32::EPSILON * surface.world.translation.abs().max_element().max(1.0)).min(0.01);
        let snap = |edge: f32| {
            let nearest = edge.round();
            if (edge - nearest).abs() <= tolerance {
                nearest
            } else {
                edge
            }
        };
        let left = snap(area[0]).floor();
        let top = snap(area[1]).floor();
        let width = snap(area[0] + area[2]).ceil() - left;
        let height = snap(area[1] + area[3]).ceil() - top;
        if !(1.0..=4096.0).contains(&width) || !(1.0..=4096.0).contains(&height) {
            return None;
        }
        let origin = Affine2::from_translation(Vec2::new(-left, -top));
        for command in &mut output.commands {
            transform_command(command, origin);
        }

        for child in frame.shader_groups[..index].iter().filter(|child| {
            child.start >= group.start && child.end <= group.end && child.start < child.end
        }) {
            let mut child = child.clone();
            child.start -= group.start;
            child.end -= group.start;
            child.clip_bounds = child
                .clip_bounds
                .map(|clip| transform_rect(origin * local, clip));
            child.surface = None;
            if let Some([start, end]) = child.mask_range {
                let output_start = output.mask_commands.len();
                output.mask_commands.extend(
                    frame
                        .mask_commands
                        .get(start..end)?
                        .iter()
                        .cloned()
                        .map(|mut mask| {
                            transform_command(&mut mask, origin * local);
                            mask
                        }),
                );
                child.mask_range = Some([output_start, output.mask_commands.len()]);
            }
            output.push_shader_group(child);
        }

        Some(Self {
            frame: output,
            width: width as u32,
            height: height as u32,
            rgb_only: surface.mode == 2,
        })
    }
}

fn transform_command(command: &mut DrawCommand, transform: Affine2) {
    command.transform = transform * command.transform;
    command.clip_bounds = command
        .clip_bounds
        .map(|bounds| transform_rect(transform, bounds));
}

fn transform_rect(transform: Affine2, [x, y, width, height]: [f32; 4]) -> [f32; 4] {
    bounds_of(
        [
            Vec2::new(x, y),
            Vec2::new(x + width, y),
            Vec2::new(x, y + height),
            Vec2::new(x + width, y + height),
        ]
        .into_iter()
        .map(|point| transform.transform_point2(point)),
    )
}

fn bounds_of(points: impl Iterator<Item = Vec2>) -> [f32; 4] {
    let (min, max) = points.fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(min, max), point| (min.min(point), max.max(point)),
    );
    [min.x, min.y, max.x - min.x, max.y - min.y]
}

pub(crate) fn command_bounds(command: &DrawCommand) -> Option<[f32; 4]> {
    command_bounds_in(command, command.transform, command.clip.quad_size)
}

fn command_bounds_in(
    command: &DrawCommand,
    transform: Affine2,
    [width, height]: [f32; 2],
) -> Option<[f32; 4]> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let bounds = match command
        .mesh
        .as_ref()
        .filter(|mesh| !mesh.vertices.is_empty())
    {
        Some(mesh) => bounds_of(
            mesh.vertices
                .iter()
                .map(|vertex| transform.transform_point2(Vec2::new(vertex[0], vertex[1]))),
        ),
        None => transform_rect(transform, [0.0, 0.0, width, height]),
    };
    let bounds = match command.clip_bounds {
        Some(clip) => intersection(bounds, clip)?,
        None => bounds,
    };
    bounds
        .iter()
        .all(|value| value.is_finite())
        .then_some(bounds)
}

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x = a[0].min(b[0]);
    let y = a[1].min(b[1]);
    [
        x,
        y,
        (a[0] + a[2]).max(b[0] + b[2]) - x,
        (a[1] + a[3]).max(b[1] + b[3]) - y,
    ]
}

fn intersection(a: [f32; 4], b: [f32; 4]) -> Option<[f32; 4]> {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    let width = (a[0] + a[2]).min(b[0] + b[2]) - x;
    let height = (a[1] + a[3]).min(b[1] + b[3]) - y;
    (width > 0.0 && height > 0.0).then_some([x, y, width, height])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_pipeline::draw::{
        BlendMode, ClipRect, ColorFilter, IntermediateLayerSurface, ShaderEffect, ShaderGroup,
        TextureId, TextureInfo,
    };

    fn quad(texture: u64, transform: Affine2) -> DrawCommand {
        let size = TextureInfo {
            width: 100,
            height: 100,
        };
        DrawCommand {
            texture: TextureId(texture),
            size,
            transform,
            opacity: 1.0,
            blend: BlendMode::Alpha,
            color: ColorFilter::default(),
            clip: ClipRect::full(size),
            clip_bounds: None,
            shader: None,
            mesh: None,
            stencil: None,
            native_emote: None,
            recovered_packet: None,
        }
    }

    #[test]
    fn extracts_the_named_group_in_its_own_coordinates() {
        let world = Affine2::from_translation(Vec2::new(216.027_02, 200.0));
        let offset = Affine2::from_translation(Vec2::splat(40.0));
        let mut frame = DrawList::new();
        frame.push(quad(1, Affine2::IDENTITY));
        frame.push(quad(2, world * offset));
        frame.push_shader_group(ShaderGroup {
            surface: Some(IntermediateLayerSurface {
                mode: 1,
                layer_revision: 7,
                world,
                crop: None,
            }),
            key: Some(ShaderGroupKey::Layer {
                layer_id: "group".into(),
                kind: LayerShaderGroupKind::Intermediate,
            }),
            start: 1,
            end: 2,
            effect: ShaderEffect {
                name: "group-composite".into(),
                uniforms: Default::default(),
                mask_texture: None,
                user_texture: None,
            },
            clip_bounds: None,
            mask_range: None,
        });

        assert!(LayerExport::from_submitted_frame(&frame, "missing", 1, 7, |_| None).is_none());
        assert!(LayerExport::from_submitted_frame(&frame, "group", 1, 8, |_| None).is_none());
        let export = LayerExport::from_submitted_frame(&frame, "group", 1, 7, |_| None).unwrap();
        assert_eq!(
            (export.width, export.height, export.rgb_only),
            (140, 140, false)
        );
        assert_eq!(export.frame.commands.len(), 1);
        assert_eq!(export.frame.commands[0].texture, TextureId(2));
        assert!(
            export.frame.commands[0]
                .transform
                .translation
                .abs_diff_eq(offset.translation, 0.001)
        );
        assert!(export.frame.shader_groups.is_empty());

        let cropped_sprite = &mut frame.commands[1];
        cropped_sprite.transform *= Affine2::from_translation(Vec2::splat(10.0));
        cropped_sprite.clip.quad_size = [80.0, 80.0];
        let full_sprite = LayerExport::from_submitted_frame(&frame, "group", 1, 7, |_| {
            Some((
                TextureInfo {
                    width: 100,
                    height: 100,
                },
                [10, 10, 80, 80],
            ))
        })
        .unwrap();
        assert_eq!((full_sprite.width, full_sprite.height), (140, 140));
        frame.commands[1] = quad(2, world * offset);

        let surface = frame.shader_groups[0].surface.as_mut().unwrap();
        surface.mode = 2;
        surface.crop = Some([50.0, 60.0, 20.0, 30.0]);
        let cropped = LayerExport::from_submitted_frame(&frame, "group", 2, 7, |_| None).unwrap();
        assert_eq!(
            (cropped.width, cropped.height, cropped.rgb_only),
            (20, 30, true)
        );
        assert!(
            cropped.frame.commands[0]
                .transform
                .translation
                .abs_diff_eq(Vec2::new(-10.0, -20.0), 0.001)
        );
    }
}
