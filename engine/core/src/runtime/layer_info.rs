//! Synchronous script queries must include emitted, not-yet-dispatched layers.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::sync::Arc;

use asb_interpreter::Event;

use crate::compositor::{Compositor, TextureInfo};

#[derive(Default)]
pub(super) struct LayerQueryState {
    scene: Compositor,
    projection: Option<SceneProjection>,
    pub(super) memory_audio: crate::save::AudioSnapshot,
    pub(super) memory_text: Option<crate::save::MessageTextSnapshot>,
    accepted_revisions: HashMap<String, (u64, u64)>,
    sync_reports: usize,
    dimensions: HashMap<String, Option<(u32, u32)>>,
}

#[derive(Default)]
struct SceneProjection {
    scene: Compositor,
    commands: Vec<Arc<[Event]>>,
}

// The host may still be dispatching earlier commands when another callback
// reads the scene. Keep pending edits out of the committed state, and reuse
// the projection while Lua appends commands to the same prefix.
fn project_scene<'a>(
    committed: &'a Compositor,
    projection: &'a mut Option<SceneProjection>,
    pending: &[&Arc<[Event]>],
) -> &'a Compositor {
    if pending.is_empty() {
        *projection = None;
        return committed;
    }
    let projection = projection.get_or_insert_with(|| {
        let mut projection = SceneProjection::default();
        projection.scene.sync_query_scene_from(committed);
        projection
    });
    let extends_projection = pending.len() >= projection.commands.len()
        && pending.iter().zip(&projection.commands)
            .all(|(current, previous)| Arc::ptr_eq(current, previous));
    if !extends_projection {
        projection.scene.sync_query_scene_from(committed);
        projection.commands.clear();
    }
    for events in &pending[projection.commands.len()..] {
        for event in events.iter() {
            if LayerQueryState::observes(event) {
                projection.scene.apply_event(event);
            }
        }
        projection.commands.push(Arc::clone(events));
    }
    &projection.scene
}

impl LayerQueryState {
    pub fn scene_after(&mut self, pending: &[&Arc<[Event]>]) -> &Compositor {
        project_scene(&self.scene, &mut self.projection, pending)
    }

    pub fn memory_scene(&mut self, pending: &[&Arc<[Event]>]) -> crate::save::MemoryScene {
        let scene = project_scene(&self.scene, &mut self.projection, pending);
        crate::save::MemoryScene {
            scene: scene.scene_snapshot(),
            audio: self.memory_audio.clone(),
            message_text: self.memory_text.clone(),
        }
    }

    pub fn sync_dragged_slider(&mut self, scene: &Compositor) {
        self.projection = None;
        self.scene.sync_dragged_slider(scene);
    }

    pub fn sync_clock(&mut self, scene: &Compositor, mut cached: impl FnMut(&str) -> Option<TextureInfo>) {
        self.projection = None;
        let ids = self.scene.sync_query_clock_from(scene, &mut self.accepted_revisions);
        for id in ids {
            if let Some(file) = self.scene.scene().get(id).and_then(|layer| layer.file.as_ref())
                && let Some(info) = cached(file)
            {
                self.dimensions.insert(file.clone(), Some((info.width, info.height)));
            }
        }
    }

    pub fn sync(
        &mut self,
        scene: &Compositor,
        mut cached: impl FnMut(&str) -> Option<TextureInfo>,
    ) {
        self.projection = None;
        let started=std::time::Instant::now();
        let copied=self.scene.sync_query_changes_from(scene, &mut self.accepted_revisions);
        let mut live = HashSet::new();
        for layer in scene.scene().all_layers() {
            if let Some(file) = &layer.file {
                live.insert(file.as_str());
                if let Some(info) = cached(file) {
                    self.dimensions
                        .insert(file.clone(), Some((info.width, info.height)));
                }
            }
        }
        self.dimensions
            .retain(|file, _| live.contains(file.as_str()));
        let us=started.elapsed().as_micros();
        if us>=2000 && self.sync_reports<24 {
            self.sync_reports+=1;
            crate::core_info!("[layer-query-sync] copied={} total={} sync_us={} sample={}/24",copied,scene.scene().len(),us,self.sync_reports);
        }
    }

    pub fn observes(event: &Event) -> bool {
        matches!(
            event,
            Event::Layer(_)
                | Event::Slider { .. }
                | Event::UiDelete { .. }
                | Event::AllDelete { .. }
                | Event::LayerRename { .. }
                | Event::LayerTween { .. }
                | Event::LayerTweenDelete { .. }
                | Event::Anime { .. }
                | Event::TweenSetStart
                | Event::TweenSetEnd
        )
    }

    pub fn observe(&mut self, event: &Event) {
        // Reuse the compositor reducer, including parent creation, subtree
        // deletion, property merge and rename. Never render or dispatch media.
        if Self::observes(event) {
            self.projection = None;
            self.scene.apply_event(event);
        }
    }

    pub fn sync_layer(
        &mut self,
        scene: &Compositor,
        id: &str,
        cached: impl FnOnce(&str) -> Option<TextureInfo>,
    ) {
        self.projection = None;
        self.scene.clock_ms = scene.clock_ms();
        if let Some(layer) = scene.scene().get(id) {
            self.scene.scene.ensure(id);
            *self.scene.scene.get_mut(id).unwrap() = layer.clone();
            if let Some(file) = &layer.file
                && let Some(info) = cached(file)
            {
                self.dimensions
                    .insert(file.clone(), Some((info.width, info.height)));
            }
        } else {
            self.scene.scene.delete(id);
        }
    }

    pub fn get(
        &mut self,
        id: &str,
        pending: &[&Arc<[Event]>],
        dimensions: impl FnMut(&str) -> Option<(u32, u32)>,
    ) -> Option<HashMap<String, String>> {
        let scene = project_scene(&self.scene, &mut self.projection, pending);
        Self::layer_info(scene, &mut self.dimensions, id, dimensions)
    }

    fn layer_info(
        scene: &Compositor,
        cache: &mut HashMap<String, Option<(u32, u32)>>,
        id: &str,
        mut dimensions: impl FnMut(&str) -> Option<(u32, u32)>,
    ) -> Option<HashMap<String, String>> {
        let layer = scene.scene().get(id)?;
        let props = crate::compositor::build::resolved_props(layer, scene.clock_ms());
        let needs_dimensions =
            props.clip_rect().is_none() && (props.width.is_none() || props.height.is_none());
        let texture_info = layer
            .file
            .as_deref()
            .filter(|file| needs_dimensions && !file.is_empty())
            .and_then(|file| {
                let size = cache.entry(file.to_string()).or_insert_with(|| dimensions(file));
                size.map(|(width, height)| TextureInfo { width, height })
            });
        Some(super::events::layer_info_entry(
            layer,
            scene.clock_ms(),
            texture_info,
        ))
    }

    pub fn all(
        &mut self,
        pending: &[&Arc<[Event]>],
        mut dimensions: impl FnMut(&str) -> Option<(u32, u32)>,
    ) -> Vec<(String, HashMap<String, String>)> {
        let scene = project_scene(&self.scene, &mut self.projection, pending);
        let mut ids: Vec<_> = scene
            .scene()
            .all_layers()
            .map(|layer| layer.id.clone())
            .collect();
        ids.sort();
        ids.into_iter()
            .filter_map(|id| Self::layer_info(scene, &mut self.dimensions, &id, &mut dimensions)
                .map(|info| (id, info)))
            .collect()
    }
}

pub(super) fn asset_dimensions(
    paths: &super::magic_path::MagicPathTable,
    file: &str,
) -> Option<(u32, u32)> {
    if file.starts_with("image/text/") {
        return None;
    }
    let resolved = super::magic_path::resolve_path(paths, file);
    // Match the texture provider's lookup order, but only read image headers.
    for path in crate::native_texture::candidates(&resolved) {
        for limit in [4096, 65536, 1048576] {
            let Some(bytes) = crate::ffi::request_asset_range(&path, 0, limit) else {
                break;
            };
            let short = bytes.len() < limit;
            if let Some(size)=crate::native_texture::header_dimensions(&bytes){return Some(size);}
            if let Ok(reader) = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()
                && let Ok(size) = reader.into_dimensions()
            {
                return Some(size);
            }
            if short {
                break;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use asb_interpreter::event::LayerEvent;

    #[test]
    #[ignore = "requires external audited position Lua block"]
    fn scoped_position_query_matches_audited_calculation() {
        use asb_interpreter::{Interpreter, InterpreterConfig};
        use std::collections::BTreeMap;
        use std::sync::{Arc, Mutex};
        let source = std::fs::read_to_string(std::env::var("ART3M1S_POSITION_QUERY_AUDIT").unwrap()).unwrap();
        let run = |fast: bool, missing: u8, left: i32, reverse: &str, existing: bool| {
            let state = Arc::new(Mutex::new(LayerQueryState::default()));
            for (id, props) in [
                ("10.1", vec![("left", "423".to_owned())]),
                ("10.1.0.0.1.a.1", vec![("width", if missing == 4 { "0" } else { "513" }.into()), ("height", "807".into())]),
                ("10.1.0.0.1", vec![("left", left.to_string()), ("top", "-31".into())]),
                ("10.1.0.0.0", vec![("visible", "1".into())]),
            ] {
                if missing == 1 || (missing == 2 && id.ends_with(".a.1")) || (missing == 3 && id == "10.1.0.0.0") { continue; }
                let mut s = state.lock().unwrap();
                s.observe(&Event::Layer(LayerEvent::Create { id: id.into(), file: String::new() }));
                s.observe(&Event::Layer(LayerEvent::SetProperties { id: id.into(),
                    properties: props.into_iter().map(|(k, v)| (k.into(), v)).collect() }));
            }
            // These unrelated assets must never be probed by the scoped path.
            for n in 0..60 {
                state.lock().unwrap().observe(&Event::Layer(LayerEvent::Create {
                    id: format!("90.{n}"), file: format!("unrelated/{n}"),
                }));
            }
            let mut it = Interpreter::new(InterpreterConfig::default());
            it.set_engine_callbacks(Box::new(super::super::callbacks::FfiCallbacks {
                input: Default::default(), magic_paths: Default::default(), layer_info: Arc::clone(&state),
                png_comments: Default::default(), savepath: "save".into(), volumes: Default::default(),
                debug_skip_active: Default::default(), script_status: Default::default(),
                script_status_request: Arc::new(std::sync::atomic::AtomicU16::new(crate::runtime::NO_SCRIPT_STATUS_REQUEST)),
                emote: Default::default(),
            }));
            it.load_script("position", &format!("[lua]\n{source}\n[/lua]\n[stop]\n")).unwrap();
            if !fast { it.lua().load(&source).exec().unwrap(); }
            for (k, v) in [("g.screen_width", "960"), ("g.screen_height", "544"),
                ("fg_eyelv", "34"), ("f_id", "10.1"), ("fg_name", "actor"),
                ("fg_pos.actor", if existing { "277" } else { "0" }),
                ("mode", "0"), ("now", "now"), ("reverse", reverse),
                ("pos_rout", if existing { "960" } else { "0" })] {
                it.set_variable(k, asb_interpreter::Value::String(v.into()));
            }
            it.lua().load("getPosCalc(__engine)").exec().unwrap();
            let globals: BTreeMap<_, _> = it.variables().iter_local().map(|(k, v)| (k.clone(), v.to_string())).collect();
            let queried: BTreeMap<_, _> = it.variables().iter_temp()
                .filter(|(k, _)| ["10.1", "10.1.0.0.1.a.1", "10.1.0.0.1", "10.1.0.0.0"].iter()
                    .any(|id| k.strip_prefix(&format!("l.li.{id}.")).is_some_and(|prop| !prop.contains('.'))))
                .map(|(k, v)| (k.clone(), v.to_string())).collect();
            let tags = Arc::new(Mutex::new(Vec::new()));
            let emitted = Arc::clone(&tags);
            it.set_callback(move |event| {
                if let Event::Layer(LayerEvent::SetProperties { id, properties }) = event {
                    emitted.lock().unwrap().push((id, properties.into_iter().collect::<BTreeMap<_, _>>()));
                } else { panic!("unexpected position event: {event:?}"); }
                asb_interpreter::CallbackResult::Continue
            });
            it.drain_queued_tags_only().unwrap();
            let tags = tags.lock().unwrap().clone();
            if fast {
                assert!(state.lock().unwrap().dimensions.is_empty(), "must not probe unrelated assets");
            } else {
                assert_eq!(state.lock().unwrap().dimensions.len(), 60, "baseline enumerates unrelated assets");
            }
            (globals, queried, tags)
        };
        for missing in 0..5 {
            for left in [-53, 0, 47] {
                for reverse in ["none", "1"] {
                    for existing in [false, true] {
                        assert_eq!(run(false, missing, left, reverse, existing), run(true, missing, left, reverse, existing),
                            "missing={missing} left={left} reverse={reverse} existing={existing}");
                    }
                }
            }
        }
    }

    #[test]
    fn lua_creation_and_next_lua_query_work_in_one_interpreter_run() {
        use asb_interpreter::{CallbackResult, Interpreter, InterpreterConfig};
        use std::sync::{Arc, Mutex};

        let state = Arc::new(Mutex::new(LayerQueryState::default()));
        state
            .lock()
            .unwrap()
            .dimensions
            .insert("body".into(), Some((1024, 760)));
        let mut interpreter = Interpreter::new(InterpreterConfig::default());
        interpreter.set_engine_callbacks(Box::new(super::super::callbacks::FfiCallbacks {
            input: Default::default(),
            magic_paths: Default::default(),
            layer_info: Arc::clone(&state),
            png_comments: Default::default(),
            savepath: "save".into(),
            volumes: Default::default(),
            debug_skip_active: Default::default(),
            script_status: Default::default(),
            script_status_request: std::sync::Arc::new(std::sync::atomic::AtomicU16::new(crate::runtime::NO_SCRIPT_STATUS_REQUEST)),
            emote: Default::default(),
        }));
        interpreter.set_callback(move |event| {
            state.lock().unwrap().observe(&event);
            CallbackResult::Continue
        });
        interpreter
            .load_script(
                "main",
                r#"
[lua]
function createCharacter(e)
    e:tag{"lyc", id="10.1.6.0.0.1.a.1", file="body"}
    e:tag{"var", name="immediate", system="get_layer_info", id="10.1.6.0.0.1.a.1", writelocal=1}
    e:tag{"var", name="bar_left", data=(960-tonumber(e:var("immediate.width"))*2)/2}
    e:tag{"var", name="button_center", data=tonumber(e:var("immediate.width"))/2}
    e:tag{"lyprop", id="10.1.6.0.0.1.a.1", left=35, clip="0,0,480,40"}
    e:tag{"var", name="clipped", system="get_layer_info", id="10.1.6.0.0.1.a.1"}
    e:tag{"var", name="clipped_center", data=tonumber(e:var("clipped.width"))/2}
    e:enqueueTag{"lyprop", id="10.1.6.0.0.1.a.1", left=900}
    e:tag{"var", name="before_deferred", system="get_layer_info", id="10.1.6.0.0.1.a.1"}
end
function placeCharacter(e)
    e:tag{"var", name="q", system="get_layer_info", style="map"}
    e:tag{"var", name="observed_height", data=e:var("q.10.1.6.0.0.1.a.1.height")}
end
function editLayers(e)
    e:tag{"var", name="t.layer", data="'12.80'"}
    e:tag{"var", name="t.width", data=24}
    e:tag{"lyc", id="$t.layer", width="$t.width", height=16, color="0x4488AA"}
    e:tag{"lyprop", id="$t.layer", left=11}
    e:tag{"lyrename", id="$t.layer", to="13.80"}
    e:tag{"var", name="t.width", data=72}
    e:tag{"var", name="t.renamed", system="get_layer_info", style="map"}
    assert(e:var("t.renamed.13.80.left") == "11", "rename must be visible immediately")
    assert(e:var("t.renamed.12.80.width") == "0")
    e:tag{"lyc", id="$t.layer", width=12, height=8, color="0xAA8844"}
    e:enqueueTag{"lyprop", id="13.80", left=90}
    e:tag{"var", name="t.destination", data="t.before"}
    e:tag{"var", name="t.query", data="get_layer_info"}
    e:tag{"var", name="$t.destination", system="$t.query", id="13.80"}
    assert(e:var("t.before.left") == "11")
end
function checkEdits(e)
    e:tag{"var", name="t.after", system="get_layer_info", style="map"}
    assert(e:var("t.after.13.80.left") == "90")
    assert(e:var("t.after.13.80.width") == "24", "rename must be applied only once")
    assert(e:var("t.after.12.80.width") == "12")
    e:tag{"animedel", id="13.80"}
    e:tag{"var", name="t.deleted", system="get_layer_info", style="map"}
    assert(e:var("t.deleted.13.80.width") == "0", "delete alias must be visible immediately")
    assert(e:var("t.deleted.12.80.width") == "12")
end
[/lua]
[calllua function="createCharacter"]
[calllua function="placeCharacter"]
[calllua function="editLayers"]
[calllua function="checkEdits"]
[stop]
"#,
            )
            .unwrap();
        interpreter.start("main", "").unwrap();
        interpreter.run().unwrap();
        for (name, expected) in [("bar_left", "-544"), ("button_center", "512"),
            ("clipped_center", "240"), ("before_deferred.left", "35")] {
            assert_eq!(interpreter.variables().get(name).unwrap().to_string(), expected, "{name}");
        }
        assert_eq!(
            interpreter
                .variables()
                .get("observed_height")
                .unwrap()
                .to_string(),
            "40"
        );
    }

    #[test]
    fn queries_include_pending_create_props_rename_and_delete_without_rendering() {
        let mut state = LayerQueryState::default();
        let mut actual = Compositor::new();
        state.sync(&actual, |_| None);
        let create = Event::Layer(LayerEvent::Create {
            id: "10.1.6.0.0.1.a.1".into(),
            file: "body".into(),
        });
        state.observe(&create);
        assert!(actual.scene().get("10.1.6").is_none());
        let info = state
            .get("10.1.6.0.0.1.a.1", &[], |_| Some((1024, 760)))
            .unwrap();
        assert_eq!(info["width"], "1024");
        assert_eq!(info["height"], "760");
        let props = Event::Layer(LayerEvent::SetProperties {
            id: "10.1.6".into(),
            properties: HashMap::from([
                ("left".into(), "640".into()),
                ("top".into(), "-40".into()),
            ]),
        });
        state.observe(&props);
        assert_eq!(state.get("10.1.6", &[], |_| None).unwrap()["top"], "-40");
        assert!(
            state
                .all(&[], |_| panic!("cached dimensions"))
                .iter()
                .any(|(id, _)| id == "10.1.6.0.0.1.a.1")
        );
        actual.apply_event(&create);
        actual.apply_event(&props);
        state.sync(&actual, |_| None);
        state.observe(&Event::LayerRename {
            id: "10.1.6".into(),
            to: "10.2.6".into(),
        });
        assert!(state.get("10.1.6", &[], |_| None).is_none());
        assert_eq!(
            state
                .get("10.2.6.0.0.1.a.1", &[], |_| panic!("cached dimensions"))
                .unwrap()["width"],
            "1024"
        );
        state.observe(&Event::Layer(LayerEvent::Delete {
            id: "10.2.6".into(),
        }));
        assert!(state.get("10.2.6.0.0.1.a.1", &[], |_| None).is_none());
        state.sync(&Compositor::new(), |_| None);
        assert!(state.dimensions.is_empty());
    }
}
