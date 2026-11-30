//! Glue only: model evaluation stays in the recovered C adapter.
use super::*;
use super::super::emote_source_cache::{RecoveredModel, Source};
use std::ffi::CString;
use crate::render_pipeline::recovered::RecoveredPacket;
unsafe extern "C" {
 fn art3m1s_recovery_version()->*const std::ffi::c_char;
 fn art3m1s_recovery_create_prepared(path:*const std::ffi::c_char,model:u64,width:u32,height:u32,lease:*mut std::ffi::c_void,release:extern "C" fn(*mut std::ffi::c_void))->u64;
 fn art3m1s_recovery_destroy(id:u64);
 fn art3m1s_recovery_contains(id:u64,label:*const std::ffi::c_char,x:f32,y:f32)->i32;
 fn art3m1s_recovery_assign_state(id:u64,source:u64)->i32;
 fn art3m1s_recovery_share_graphics(id:u64,source:u64,detached:i32)->i32;
 fn art3m1s_recovery_command(id:u64,op:u32,label:*const std::ffi::c_char,args:*const f32,flags:u32)->i32;
 fn art3m1s_recovery_variable_label(id:u64,index:u32)->*const std::ffi::c_char;
 fn art3m1s_recovery_variable_diff(id:u64,key:*const std::ffi::c_char,label:*const std::ffi::c_char,value:f32,frames:f32,easing:f32)->i32;
 fn art3m1s_recovery_query(id:u64,op:u32,label:*const std::ffi::c_char,out:*mut f32)->i32;
 fn art3m1s_recovery_query_player(id:u64,op:u32,index:u32,frame:u32,
    label:*const std::ffi::c_char,key:*const std::ffi::c_char,values:*mut f64,output:*mut *const std::ffi::c_char)->i32;
 fn art3m1s_recovery_control_player(id:u64,op:u32,label:*const std::ffi::c_char,values:*const f32)->i32;
 fn art3m1s_recovery_physics_scale(id:u64,group:u32,value:*mut f32,write:i32)->i32;
 fn art3m1s_recovery_wind(id:u64,parameters:*const f32)->i32;
 fn art3m1s_recovery_set_rotation(id:u64,radians:f32,frames:f32,easing:f32)->i32;
 fn art3m1s_recovery_queuing(id:u64,value:*mut i32,write:i32)->i32;
 fn art3m1s_recovery_set_color(id:u64,rgba:u32,frames:f32,easing:f32)->i32;
 fn art3m1s_recovery_get_color(id:u64,rgba:*mut u32)->i32;
 fn art3m1s_recovery_advance(id:u64,frames:f32)->i32;
 fn art3m1s_recovery_round_robin(id:u64,period:u32,phase:u32)->i32;
 fn art3m1s_recovery_capture(id:u64)->u64;
 fn art3m1s_recovery_capture_batch(ids:*const u64,out:*mut u64,count:u32);
 fn art3m1s_recovery_capture_begin(ids:*const u64,out:*mut u64,count:u32)->i32;
 fn art3m1s_recovery_capture_finish();
}

pub(super) fn version() -> String {
 // The facade returns its non-null, NUL-terminated static build identifier.
 unsafe { std::ffi::CStr::from_ptr(art3m1s_recovery_version()) }.to_string_lossy().into_owned()
}
pub(super) struct RecoveryInstance {
 id: u64,
 owner: std::thread::ThreadId,
 bytes: u64,
 width: u32,
 height: u32,
 path: Arc<CString>,
 model: Arc<RecoveredModel>,
 script_refs: u32,
}

impl RecoveryInstance {
 pub(super) fn new(path: &str, source: &Arc<Source>, width: u32, height: u32) -> Result<Self, String> {
  crate::core_info!("[recovered-emote] create model={path} surface={width}x{height} bytes={}",source.bytes.len());
  let model = super::super::emote_source_cache::recovered(source, path)?;
  let path = Arc::new(CString::new(path).map_err(|_| "recovery path contains NUL")?);
  Self::new_prepared(path, model, source.bytes.len() as u64, width, height)
 }

 fn new_prepared(
  path: Arc<CString>, model: Arc<RecoveredModel>, bytes: u64, width: u32, height: u32,
 ) -> Result<Self, String> {
  // The player retains the immutable model for clone/initCore. C adopts a
  // separate lease on success and releases it after deferred teardown.
  let lease = Arc::into_raw(Arc::clone(&model)) as *mut std::ffi::c_void;
  let id = unsafe {
   art3m1s_recovery_create_prepared(path.as_ptr(), model.id, width, height, lease, release_model)
  };
  if id == 0 {
   release_model(lease);
   return Err("recovered E-Mote create failed (owner thread, PSB v2/v3/v4 and valid logical canvas required)".into());
  }
  Ok(Self { id, owner: std::thread::current().id(), bytes, width, height, path, model, script_refs: 1 })
 }

 fn fresh_player(&self) -> Result<Self, String> {
  self.owner()?;
  Self::new_prepared(
   Arc::clone(&self.path), Arc::clone(&self.model), self.bytes, self.width, self.height,
  )
 }

 pub(super) fn clone_player(&self) -> Result<Self, String> {
  let mut player = self.fresh_player()?;
  player.assign_state(self)?;
  let ratio = self.query(3, "")?;
  if ratio != 1.0 {
   player.command(EmoteLayerCommand::SetMeshDivisionRatio { ratio })?;
  }
  player.share_graphics(self, true)?;
  Ok(player)
 }

 pub(super) fn init_core(&mut self, detached: bool) -> Result<(), String> {
  let mut player = self.fresh_player()?;
  player.share_graphics(self, detached)?;
  player.script_refs = self.script_refs;
  *self = player;
  Ok(())
 }

 fn share_graphics(&self, source: &Self, detached: bool) -> Result<(), String> {
  if unsafe { art3m1s_recovery_share_graphics(self.id, source.id, i32::from(detached)) } == 1 {
   Ok(())
  } else {
   Err("recovered E-Mote graphics sharing rejected".into())
  }
 }

 pub(super) fn reference_count(&mut self, add: bool) -> Result<u32, String> {
  self.owner()?;
  if add {
   self.script_refs = self.script_refs.checked_add(1).ok_or("E-Mote reference count overflow")?;
  }
  Ok(self.script_refs)
 }
 fn owner(&self)->Result<(),String>{if self.owner==std::thread::current().id(){Ok(())}else{Err("recovered E-Mote operation requires its render owner thread".into())}}
 pub(super) fn has_canvas(&self)->bool{self.width!=0 && self.height!=0}
 pub(super) fn contains(&self,label:&str,x:f32,y:f32)->Result<bool,String>{
  self.owner()?;
  let label=CString::new(label).map_err(|_|"E-Mote shape label contains NUL")?;
  match unsafe{art3m1s_recovery_contains(self.id,label.as_ptr(),x,y)} {
   0=>Ok(false),
   1=>Ok(true),
   _=>Err("E-Mote shape query rejected".into()),
  }
 }
 pub(super) fn source_bytes(&self)->u64{self.bytes}
 pub(super) fn assign_state(&self, source: &Self) -> Result<(), String> {
  self.owner()?;
  source.owner()?;
  if unsafe { art3m1s_recovery_assign_state(self.id, source.id) } == 1 {
   Ok(())
  } else {
   Err("recovered E-Mote state assignment rejected".into())
  }
 }
 pub(super) fn command(&mut self,command:EmoteLayerCommand)->Result<(),String>{
  self.owner()?;
  let (op,label,args,flags)=match command {
   EmoteLayerCommand::SetScale{scale,origin_x,origin_y}=>(1,String::new(),[scale,origin_x,origin_y,0.],0),
   EmoteLayerCommand::SetCoord{x,y,z,angle}=>(2,String::new(),[x,y,z,angle],0),
   EmoteLayerCommand::SetVariable{label,value,frames,easing}=>(3,label,[value,frames,easing as f32,0.],0),
   EmoteLayerCommand::PlayTimeline{label,flags}=>(4,label,[0.;4],flags),
   EmoteLayerCommand::FadeInTimeline{label,frames,easing}=>(5,label,[frames,easing as f32,0.,0.],0),
   EmoteLayerCommand::FadeOutTimeline{label,frames,easing}=>(6,label,[frames,easing as f32,0.,0.],0),
   EmoteLayerCommand::StopTimeline{label}=>(7,label,[0.;4],0),
   EmoteLayerCommand::Pass=>(8,String::new(),[0.;4],0),
   EmoteLayerCommand::SetMeshDivisionRatio{ratio}=>(9,String::new(),[ratio,0.,0.,0.],0),
   EmoteLayerCommand::Step=>(10,String::new(),[0.;4],0),
   EmoteLayerCommand::Skip=>(11,String::new(),[0.;4],0),
  };
  let label=CString::new(label).map_err(|_|"recovery label contains NUL")?;
  if unsafe{art3m1s_recovery_command(self.id,op,label.as_ptr(),args.as_ptr(),flags)}==1{Ok(())}else{Err(format!("recovery command {op} rejected: label={:?} flags={flags} args={args:?}",label.to_string_lossy()))}
 }
 pub(super) fn variable_labels(&self)->Result<Vec<String>,String>{
  self.owner()?;let count=self.query(4, "")? as u32;let mut labels=Vec::with_capacity(count as usize);
  for index in 0..count {let p=unsafe{art3m1s_recovery_variable_label(self.id,index)};
   if p.is_null(){return Err("recovery variable label unavailable".into());}
   labels.push(unsafe{std::ffi::CStr::from_ptr(p)}.to_string_lossy().into_owned());}
  Ok(labels)
 }
 pub(super) fn variable_diff(&self,key:&str,label:&str,value:f32,frames:f32,easing:u32)->Result<(),String>{
  self.owner()?;let key=CString::new(key).map_err(|_|"invalid difference key")?;
  let label=CString::new(label).map_err(|_|"invalid variable label")?;
  if unsafe{art3m1s_recovery_variable_diff(self.id,key.as_ptr(),label.as_ptr(),value,frames,easing as f32)}==1{Ok(())}else{Err("recovery variable difference rejected".into())}
 }
 pub(super) fn query(&self,op:u32,label:&str)->Result<f32,String>{self.owner()?;let label=CString::new(label).map_err(|_|"recovery query label contains NUL")?;let mut value=0.;
  if unsafe{art3m1s_recovery_query(self.id,op,label.as_ptr(),&mut value)}==1{Ok(value)}else{Err("recovery query failed".into())}}
 pub(super) fn query_player(&self, query: EmotePlayerQuery, args: EmoteQueryArgs<'_>) -> Result<EmoteQueryResult,String> {
  self.owner()?;
  let label = CString::new(args.label).map_err(|_| "E-Mote query label contains NUL")?;
  let key = CString::new(args.key).map_err(|_| "E-Mote query key contains NUL")?;
  let mut values = [0.; 2];
  let mut text = std::ptr::null();
  if unsafe { art3m1s_recovery_query_player(self.id,query as u32,args.index,args.frame,label.as_ptr(),
               key.as_ptr(),values.as_mut_ptr(),&mut text) } != 1 {
   return Err("E-Mote player query rejected".into());
  }
  let label = if text.is_null() { String::new() }
   else { unsafe { std::ffi::CStr::from_ptr(text) }.to_string_lossy().into_owned() };
  Ok(EmoteQueryResult { values, label })
 }
 pub(super) fn control_player(&self, control: EmotePlayerControl, label: &str, values: &[f32;4]) -> Result<(),String> {
  self.owner()?;
  let label = CString::new(label).map_err(|_| "E-Mote control label contains NUL")?;
  if unsafe { art3m1s_recovery_control_player(self.id,control as u32,label.as_ptr(),values.as_ptr()) } == 1 {
   Ok(())
  } else {
   Err("E-Mote player control rejected".into())
  }
 }
 pub(super) fn physics_scale(&self, group: super::EmotePhysicsScale, value: Option<f32>) -> Result<f32, String> {
  self.owner()?;
  let mut result = value.unwrap_or_default();
  if unsafe { art3m1s_recovery_physics_scale(self.id, group as u32, &mut result, i32::from(value.is_some())) } == 1 {
   Ok(result)
  } else {
   Err("recovered E-Mote physics scale request rejected".into())
  }
 }
 pub(super) fn set_wind(&self, parameters: Option<[f32; 5]>) -> Result<(), String> {
  self.owner()?;
  let parameters = parameters.as_ref().map_or(std::ptr::null(), |values| values.as_ptr());
  if unsafe { art3m1s_recovery_wind(self.id, parameters) } == 1 {
   Ok(())
  } else {
   Err("recovered E-Mote wind request rejected".into())
  }
 }
 pub(super) fn set_rotation(&self, radians: f32, frames: f32, easing: f32) -> Result<(), String> {
  self.owner()?;
  if unsafe { art3m1s_recovery_set_rotation(self.id, radians, frames, easing) } == 1 {
   Ok(())
  } else {
   Err("recovered E-Mote rotation request rejected".into())
  }
 }
 pub(super) fn queuing(&self, value: Option<bool>) -> Result<bool, String> {
  self.owner()?;
  let mut result = value.map(i32::from).unwrap_or_default();
  if unsafe { art3m1s_recovery_queuing(self.id, &mut result, i32::from(value.is_some())) } == 1 {
   Ok(result != 0)
  } else {
   Err("recovered E-Mote queuing request rejected".into())
  }
 }
 pub(super) fn set_color(&self, rgba: u32, frames: f32, easing: f32) -> Result<(), String> {
  self.owner()?;
  if unsafe { art3m1s_recovery_set_color(self.id, rgba, frames, easing) } == 1 {
   Ok(())
  } else {
   Err("recovered E-Mote color request rejected".into())
  }
 }
 pub(super) fn color(&self) -> Result<u32, String> {
  self.owner()?;
  let mut rgba = 0;
  if unsafe { art3m1s_recovery_get_color(self.id, &mut rgba) } == 1 {
   Ok(rgba)
  } else {
   Err("recovered E-Mote color query rejected".into())
  }
 }
 pub(super) fn advance(&mut self,frames:f32)->bool{
  if self.owner().is_err(){return false;}unsafe{art3m1s_recovery_advance(self.id,frames)==1}
 }
 pub(super) fn set_round_robin(&self, period:u32, phase:u32)->Result<(),String>{
  self.owner()?;
  if unsafe{art3m1s_recovery_round_robin(self.id,period,phase)}==1 {Ok(())}
  else {Err("E-Mote round-robin phase must be less than its period".into())}
 }
 pub(super) fn id(&self)->u64{self.id}
 pub(super) fn build_commands(&mut self)->Result<Vec<DrawCommand>,String>{
  let handle=if self.owner().is_ok(){unsafe{art3m1s_recovery_capture(self.id)}}else{0};
  self.build_captured_commands(handle)
 }
 pub(super) fn build_captured_commands(&mut self,handle:u64)->Result<Vec<DrawCommand>,String>{
  // Keep failures in the ordered list: frame_begin would erase an error set here.
  let packet=if self.owner().is_ok(){RecoveredPacket::from_handle(handle)}else{None}
   .unwrap_or_else(||{crate::core_warn!("recovered packet capture failed; submitting explicit failed snapshot");RecoveredPacket::failed()});
  let size=TextureInfo{width:self.width,height:self.height};
  Ok(vec![DrawCommand{texture:TextureId(0),size,transform:Affine2::IDENTITY,opacity:1.,blend:BlendMode::Alpha,color:ColorFilter::default(),clip:ClipRect::full(size),clip_bounds:Some([0.,0.,self.width as f32,self.height as f32]),shader:None,mesh:None,stencil:None,native_emote:None,recovered_packet:Some(packet)}])
 }
}
impl Drop for RecoveryInstance {fn drop(&mut self){unsafe{art3m1s_recovery_destroy(self.id)}}}

extern "C" fn release_model(lease:*mut std::ffi::c_void){
 unsafe{drop(Arc::from_raw(lease as *const super::super::emote_source_cache::RecoveredModel));}
}

// Returned handles must all be adopted by RecoveredPacket in this owner call.
pub(super) fn capture_batch(ids:&[u64],deferred:bool)->Vec<u64>{
 let mut out=vec![0;ids.len()];
 if deferred && (1..=4).contains(&ids.len()) && unsafe{art3m1s_recovery_capture_begin(ids.as_ptr(),out.as_mut_ptr(),ids.len() as u32)}==1{return out;}
 for (input,output) in ids.chunks(64).zip(out.chunks_mut(64)){unsafe{art3m1s_recovery_capture_batch(input.as_ptr(),output.as_mut_ptr(),input.len() as u32)}}
 out
}
pub(super) fn finish_capture(){unsafe{art3m1s_recovery_capture_finish()}}
