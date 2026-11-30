//! 回溯日志（backlog）子系统。
//!
//! 按页存储剧情历史：每页 = 文本段落 + 再现该页所需的标签序列
//! （font / print / rt / ruby 等）。对应 Artemis 的以下标签与查询：
//! - `backlog`：allow / messagelayer / includefont / hide / layer / clear；
//! - `writebacklog`：mode=1 时换页把当前页存入历史（文档缺省 0 不存入）；
//! - `rp` 的 backlog 参数：0/1 逐次覆盖 writebacklog 的设置；
//! - `var system=get_backlog_size / get_backlog_tags / get_message_tags`：
//!   查询接口在 [`crate::text::render::FontState`] 上（`get_backlog_*`），
//!   数据来源即本模块的 [`Backlog`]。
//!
//! 页内标签的记录由 `GlyphTextRenderer` 在消费文本事件时同步进行
//! （见 `MessageLayer::page_tags`），换页（rp）时按配置搬入 [`Backlog`]。

use asb_interpreter::event::{BacklogLayerCommand, BacklogLayerQuery};
use asb_interpreter::variable::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// 历史页数上限的缺省值。超过后丢弃最旧的页。
pub const DEFAULT_BACKLOG_MAX_PAGES: usize = 100;
pub(crate) const DEFAULT_BACKLOG_RUBY_SIZE: f32 = 8.0;

/// 转义标签参数值：反斜杠与双引号需要转义，才能安全放进 `key="value"`。
fn escape_attr(v: &str) -> String {
    v.replace('\\', "\\\\").replace('"', "\\\"")
}

/// 把 raw 参数表序列化为 `[name k="v" …]` 形式的标签字符串。
/// 键按字典序排序，保证输出确定（可测试、可比对存档）。
fn tag_with_params(name: &str, params: &HashMap<String, String>) -> String {
    let mut keys: Vec<&String> = params.keys().collect();
    keys.sort();
    let mut s = format!("[{name}");
    for k in keys {
        s.push_str(&format!(" {k}=\"{}\"", escape_attr(&params[k])));
    }
    s.push(']');
    s
}

/// 历史页里记录的单条「再现标签」。
///
/// `get_backlog_tags` / `get_message_tags` 把它们序列化为可交给
/// `tag` 标签逐条执行的标签字符串，从而重现该页文本。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BacklogTag {
    /// 剧情文本段落。再现时以 `[print data="…"]` 执行（print 标签用于
    /// 把字符串显示为剧情文本，正是再现场景所需）。
    Text(String),
    /// 换行，再现为 `[rt]`。
    LineBreak,
    /// 字体设置，再现为 `[font k="v" …]`（参数表原样保留）。
    Font(HashMap<String, String>),
    /// Preserve the native reset marker: script-driven page replay uses it
    /// to distinguish dialogue from temporary menu text appended afterward.
    FontInit,
    /// 注音开始，再现为 `[ruby text="…"]`。
    RubyStart(String),
    /// 注音结束，再现为 `[/ruby]`。
    RubyEnd,
    Indent { pair: String, range: Option<usize>, nest: bool, logical_range: bool },
    IndentModify(i32),
    /// Private cross-page state for our own saved message/backlog records.
    IndentState(String),
}

impl BacklogTag {
    /// 序列化为可交给 `tag` 标签执行的标签字符串。
    pub fn to_tag_string(&self) -> String {
        match self {
            BacklogTag::Text(t) => format!("[print data=\"{}\"]", escape_attr(t)),
            BacklogTag::LineBreak => "[rt]".to_string(),
            BacklogTag::Font(params) => tag_with_params("font", params),
            BacklogTag::FontInit => "[fontinit]".into(),
            BacklogTag::RubyStart(t) => format!("[ruby text=\"{}\"]", escape_attr(t)),
            BacklogTag::RubyEnd => "[/ruby]".to_string(),
            BacklogTag::Indent { pair, range, nest, logical_range } => format!(
                "[indent pair=\"{}\" range=\"{}\" nest=\"{}\" logicalrange=\"{}\"]",
                escape_attr(pair), range.unwrap_or(0), i32::from(*nest), i32::from(*logical_range)),
            BacklogTag::IndentModify(count) => format!("[indentmodify unindent=\"{count}\"]"),
            // IET quoted attributes do not round-trip JSON's escaped quotes.
            // A private ASCII payload also avoids locale-dependent parsing.
            BacklogTag::IndentState(data) => format!("[__art3_indent_state data=\"{}\"]",
                data.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>()),
        }
    }
}

/// 一页历史：文本段落 + 再现所需的标签序列。
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BacklogPage {
    /// 页首字体快照（页开始时当前字体的 raw 参数表）。
    /// `get_backlog_tags` 的 allfont=1 时作为开头的 `[font …]` 输出；
    /// `backlog includefont=0` 时不存（为 None）。
    pub page_font: Option<HashMap<String, String>>,
    /// 页内按发生顺序记录的再现标签序列。
    pub tags: Vec<BacklogTag>,
    /// Snapshot of `s.backlog.annotation` from the page break.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub annotation: String,
    /// Height of this page's recorded text layout in stage coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_height: Option<f32>,
}

impl BacklogPage {
    fn geometry_height(&self) -> f32 {
        if let Some(height) = self.layout_height.filter(|height| height.is_finite() && *height > 0.0) {
            return height;
        }
        // Older saves retain font and line-break tags without page geometry.
        let mut font = super::render::FontDesc::default();
        if let Some(settings) = &self.page_font {
            font.merge_raw(settings);
        }
        for tag in &self.tags {
            if let BacklogTag::Font(settings) = tag {
                font.merge_raw(settings);
            }
        }
        let text = self.plain_text();
        let lines = text.bytes().filter(|byte| *byte == b'\n').count() + 1;
        let body = font.size.unwrap_or(40.0);
        let ruby = font.ruby_size.unwrap_or(DEFAULT_BACKLOG_RUBY_SIZE);
        (body + ruby + font.spacetop.unwrap_or_default() + font.spacemiddle.unwrap_or_default()
            + font.spacebottom.unwrap_or_default()).max(1.0) * lines as f32
    }

    /// 该页是否含有实际文本（无文本的页不值得入库）。
    pub fn has_text(&self) -> bool {
        self.tags.iter().any(|t| matches!(t, BacklogTag::Text(_)))
    }

    /// 该页的纯文本内容（换行为 `\n`），供历史界面直接显示。
    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        for t in &self.tags {
            match t {
                BacklogTag::Text(t) => s.push_str(t),
                BacklogTag::LineBreak => s.push('\n'),
                _ => {}
            }
        }
        s
    }

    /// 再现该页所需的标签字符串序列。
    ///
    /// `allfont=true` 时在开头附上页首字体的 `[font …]` 标签
    /// （对应 get_backlog_tags 的 allfont=1；页首字体缺失时不附）。
    pub fn reproduction_tags(&self, allfont: bool) -> Vec<String> {
        let mut out = Vec::with_capacity(self.tags.len() + 1);
        if allfont
            && let Some(f) = &self.page_font
            && !f.is_empty()
        {
            out.push(tag_with_params("font", f));
        }
        out.extend(self.tags.iter().map(BacklogTag::to_tag_string));
        out
    }
}

/// `backlog` 标签的配置（allow 之外的参数解释器尚未透传，
/// 字段与缺省值先按文档备好，事件字段补齐后即可直接落值）。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BacklogSettings {
    /// Controls the built-in history UI; script-owned history still records pages.
    pub allow: bool,
    /// 历史文本用的消息层 ID（文档默认 "backlog"）。
    pub message_layer: String,
    /// 是否把字体信息带入历史（文档默认 1）。
    /// 为 false 时入库的页不含页首字体与页内 font 标签。
    pub include_font: bool,
    /// 进入历史时临时隐藏的图层 ID 数组。
    pub hide: Vec<String>,
    /// 进入历史时自动显示且 visible 同步的图层 ID（缺省禁用）。
    pub layer: Option<String>,
}

impl Default for BacklogSettings {
    fn default() -> Self {
        Self {
            allow: true,
            message_layer: "backlog".to_string(),
            include_font: true,
            hide: Vec::new(),
            layer: None,
        }
    }
}

/// 历史存储本体：按页保存，超过上限丢最旧页。
#[derive(Debug, Default)]
pub struct Backlog {
    // Stored pages are immutable; sharing them avoids duplicate history copies
    // and lets snapshot caches retain serialization across front eviction.
    pages: VecDeque<Arc<BacklogPage>>,
    revision: Arc<()>,
    /// 页数上限（0 视为不限制不合理，构造时给缺省值）。
    pub max_pages: usize,
    /// `writebacklog` 的 mode：true=换页存入历史。文档缺省 0（不存入）。
    pub write_mode: bool,
    /// `backlog` 标签的配置。
    pub settings: BacklogSettings,
    layer: BacklogLayer,
}

#[derive(Debug, Clone, Default)]
struct BacklogLayer {
    id: Option<String>,
    bound: bool,
    range: Option<(usize, usize)>,
    scroll_max: f32,
    top: Option<f32>,
    scene_top: f32,
    offsets: VecDeque<f32>,
    margins: [f32; 3],
}

impl Backlog {
    pub fn new() -> Self {
        Self {
            pages: VecDeque::new(),
            revision: Arc::new(()),
            max_pages: DEFAULT_BACKLOG_MAX_PAGES,
            write_mode: false,
            settings: BacklogSettings::default(),
            layer: BacklogLayer::default(),
        }
    }

    /// 已存页数（get_backlog_size 的数据源）。
    pub fn size(&self) -> usize {
        self.pages.len()
    }

    /// 取第 `page` 页（0 起，0=最旧页）。
    pub fn page(&self, page: usize) -> Option<&BacklogPage> {
        self.pages.get(page).map(Arc::as_ref)
    }

    // A retained token cannot be reused for another history/revision (no ABA
    // after clear, replacement or allocator reuse). Settings don't alter pages.
    pub(crate) fn snapshot_revision(&self) -> &Arc<()> {
        &self.revision
    }

    pub(crate) fn snapshot_pages(&self) -> impl Iterator<Item = &Arc<BacklogPage>> {
        self.pages.iter()
    }

    pub(crate) fn sync_preview(&self, preview: &mut Self) {
        if !Arc::ptr_eq(&self.revision, &preview.revision) {
            preview.pages.clone_from(&self.pages);
            preview.revision = self.revision.clone();
        }
        preview.max_pages = self.max_pages;
        preview.write_mode = self.write_mode;
        preview.settings.clone_from(&self.settings);
        preview.layer.clone_from(&self.layer);
    }

    /// `backlog clear=1`：清除当前存储的全部历史。
    pub fn clear(&mut self) {
        if !self.pages.is_empty() {
            self.pages.clear();
            self.layer.offsets.clear();
            self.layer.range = None;
            self.layer.top = None;
            self.layer.scroll_max = 0.0;
            self.revision = Arc::new(());
        }
    }

    /// `writebacklog mode=` 的消费入口。
    pub fn set_write_mode(&mut self, mode: bool) {
        self.write_mode = mode;
    }

    /// `rp` 换页时是否入库：backlog 参数 0/1 无视 writebacklog，
    /// 缺省（None 或其他值）按 writebacklog 的 mode。
    pub fn should_store(&self, rp_backlog: Option<i32>) -> bool {
        match rp_backlog {
            Some(1) => true,
            Some(0) => false,
            _ => self.write_mode,
        }
    }

    /// 把一页存入历史：
    /// - 页内无文本时丢弃；
    /// - includefont=false 时剥掉页首字体与页内 font 标签；
    /// - 超过 max_pages 丢最旧页。
    pub fn push_page(&mut self, mut page: BacklogPage) {
        if !page.has_text() {
            return;
        }
        if !self.settings.include_font {
            page.page_font = None;
            page.tags.retain(|t| !matches!(t, BacklogTag::Font(_)));
        }
        self.pages.push_back(Arc::new(page));
        self.layer.offsets.push_back(0.0);
        while self.max_pages > 0 && self.pages.len() > self.max_pages {
            self.pages.pop_front();
            self.layer.offsets.pop_front();
        }
        self.revision = Arc::new(());
    }

    pub(crate) fn apply_layer_command(&mut self, command: &BacklogLayerCommand) -> Vec<(String, Value)> {
        if let Some(id) = &command.id {
            self.layer.id = Some(id.clone());
        }
        if let Some(write) = command.write {
            self.set_write_mode(write);
        }
        if let Some(include_font) = command.include_font {
            self.settings.include_font = include_font;
        }
        if let Some(bind) = command.bind.filter(|bind| !bind || !self.pages.is_empty()) {
            self.layer.bound = bind;
            self.layer.range = None;
            self.layer.scroll_max = 0.0;
            self.layer.top = None;
        }
        // Native checks the displayed minimum (initially -1 on a new bind).
        if command.clear && self.layer.range.is_none() {
            self.clear();
        }

        let int = |value: Option<usize>| Value::Int(value.map_or(-1, |index| index as i64));
        let page = command.page.and_then(|index| self.page(index).map(|page| (index, page)));
        let answers = command.queries.iter().filter_map(|(query, destination)| {
            let value = match query {
                BacklogLayerQuery::PageCount => Value::Int(self.size() as i64),
                BacklogLayerQuery::DisplayedMin => int(self.layer.range.map(|(first, _)| first)),
                BacklogLayerQuery::DisplayedMax => int(self.layer.range.map(|(_, last)| last)),
                BacklogLayerQuery::ScrollMax => Value::Int(self.layer.scroll_max as i64),
                BacklogLayerQuery::PageAnnotation => Value::String(page?.1.annotation.clone()),
                BacklogLayerQuery::PageOffset => {
                    Value::Int(self.layer.offsets.get(page?.0).copied().unwrap_or_default() as i64)
                }
            };
            Some((destination.clone(), value))
        }).collect();

        for (margin, value) in self.layer.margins.iter_mut().zip([
            command.margin_top, command.margin_middle, command.margin_bottom,
        ]) {
            if let Some(value) = value {
                *margin = value;
            }
        }
        answers
    }

    pub(crate) fn layout_layer(&mut self, viewport_height: f32, requested_top: Option<f32>) -> bool {
        if !self.layer.bound || self.pages.is_empty() {
            return false;
        }
        let [margin_top, margin_middle, margin_bottom] = self.layer.margins;
        let mut offset = margin_top;
        for (page, start) in self.pages.iter().zip(&mut self.layer.offsets) {
            *start = offset;
            offset += page.geometry_height() + margin_middle;
        }
        let scroll_max = viewport_height - (offset - margin_middle + margin_bottom);
        let min_top = scroll_max.min(0.0);
        let requested_top = requested_top.filter(|top| top.is_finite());
        let top = requested_top.or(self.layer.top).unwrap_or(min_top).clamp(min_top, 0.0);
        self.layer.top = Some(top);
        self.layer.scene_top = requested_top.unwrap_or_default();
        self.layer.scroll_max = scroll_max;
        self.layer.range = None;
        for (index, (page, start)) in self.pages.iter().zip(&self.layer.offsets).enumerate() {
            let y = start + top;
            let bottom = y + page.geometry_height();
            if bottom >= 0.0 && y < viewport_height {
                self.layer.range = Some(match self.layer.range {
                    Some((first, _)) => (first, index),
                    None => (index, index),
                });
            }
        }
        true
    }

    pub(crate) fn bound_layer_id(&self) -> Option<&str> {
        self.layer.bound.then(|| self.layer.id.as_deref().unwrap_or("backlog"))
    }

    pub(crate) fn displayed_pages(&self) -> Vec<(usize, Arc<BacklogPage>, f32)> {
        let Some((first, last)) = self.layer.range else {
            return Vec::new();
        };
        let top = self.layer.top.unwrap_or_default() - self.layer.scene_top;
        self.pages.iter().zip(&self.layer.offsets).enumerate()
            .skip(first).take(last - first + 1)
            .map(|(index, (page, offset))| (index, page.clone(), offset + top))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_page(s: &str) -> BacklogPage {
        BacklogPage {
            page_font: Some(HashMap::from([("size".to_string(), "40".to_string())])),
            tags: vec![BacklogTag::Text(s.to_string())],
            ..Default::default()
        }
    }

    #[test]
    fn backlog_layer_queries_follow_binding_and_page_lifecycle() {
        use BacklogLayerQuery::*;

        fn query(backlog: &mut Backlog, kind: BacklogLayerQuery, page: Option<usize>) -> Option<Value> {
            backlog.apply_layer_command(&BacklogLayerCommand {
                page, queries: vec![(kind, "t.result".into())], ..Default::default()
            }).pop().map(|(_, value)| value)
        }

        let mut backlog = Backlog::new();
        backlog.apply_layer_command(&BacklogLayerCommand { bind: Some(true), ..Default::default() });
        assert_eq!(query(&mut backlog, DisplayedMin, None), Some(Value::Int(-1)));
        assert_eq!(query(&mut backlog, PageAnnotation, Some(0)), None);

        for annotation in ["first", "second"] {
            backlog.push_page(BacklogPage {
                annotation: annotation.into(), layout_height: Some(36.0), ..text_page(annotation)
            });
        }
        assert_eq!(query(&mut backlog, PageCount, None), Some(Value::Int(2)));
        assert_eq!(query(&mut backlog, PageAnnotation, Some(1)), Some(Value::String("second".into())));
        assert_eq!(query(&mut backlog, PageOffset, Some(1)), Some(Value::Int(0)));

        backlog.apply_layer_command(&BacklogLayerCommand { bind: Some(true), ..Default::default() });
        assert_eq!(query(&mut backlog, DisplayedMin, None), Some(Value::Int(-1)));
        backlog.layout_layer(360.0, None);
        assert_eq!(query(&mut backlog, DisplayedMin, None), Some(Value::Int(0)));
        assert_eq!(query(&mut backlog, DisplayedMax, None), Some(Value::Int(1)));
        assert_eq!(query(&mut backlog, ScrollMax, None), Some(Value::Int(288)));
        assert_eq!(query(&mut backlog, PageOffset, Some(1)), Some(Value::Int(36)));

        backlog.apply_layer_command(&BacklogLayerCommand { clear: true, ..Default::default() });
        assert_eq!(backlog.size(), 2);
        backlog.apply_layer_command(&BacklogLayerCommand { bind: Some(false), ..Default::default() });
        assert_eq!(query(&mut backlog, DisplayedMin, None), Some(Value::Int(-1)));
        assert_eq!(query(&mut backlog, ScrollMax, None), Some(Value::Int(0)));
        backlog.apply_layer_command(&BacklogLayerCommand { clear: true, ..Default::default() });
        assert_eq!(backlog.size(), 0);
    }

    #[test]
    fn restored_legacy_pages_keep_distinct_positions_and_clip_top() {
        let legacy = r#"{"page_font":{"size":"28"},"tags":[{"Text":"line"}]}"#;
        let mut backlog = Backlog::new();
        for _ in 0..3 {
            backlog.push_page(serde_json::from_str(legacy).unwrap());
        }
        backlog.apply_layer_command(&BacklogLayerCommand { bind: Some(true), ..Default::default() });
        backlog.layout_layer(50.0, None);
        assert_eq!(backlog.layer.scroll_max, -58.0);
        assert_eq!(backlog.layer.top, Some(-58.0));
        assert_eq!(backlog.layer.range, Some((1, 2)));
        assert_eq!(backlog.layer.offsets, [0.0, 36.0, 72.0]);

        backlog.layout_layer(50.0, Some(10.0));
        assert_eq!(backlog.layer.top, Some(0.0));
        assert_eq!(backlog.layer.range, Some((0, 1)));
        assert_eq!(backlog.displayed_pages()[0].2, -10.0);
        backlog.clear();
        assert_eq!(backlog.layer.range, None);
        assert_eq!(backlog.layer.scroll_max, 0.0);
    }

    #[test]
    fn save_history_shares_pages_and_survives_eviction_and_clear() {
        let mut backlog = Backlog::new();
        backlog.max_pages = 1;
        backlog.push_page(text_page("first"));
        let snapshot = crate::save::HistorySnapshot::capture(&backlog);
        assert!(Arc::ptr_eq(&snapshot.pages[0], backlog.snapshot_pages().next().unwrap()));
        let copy = snapshot.clone();
        assert!(Arc::ptr_eq(&snapshot.pages[0], &copy.pages[0]));
        backlog.push_page(text_page("second"));
        backlog.clear();
        assert_eq!(snapshot.pages[0].plain_text(), "first");
        let json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(json["pages"][0], serde_json::to_value(snapshot.pages[0].as_ref()).unwrap());
        let restored: crate::save::HistorySnapshot = serde_json::from_value(json).unwrap();
        assert_eq!(restored, snapshot);
    }

    #[test]
    fn snapshot_identity_tracks_stored_pages_not_settings_or_rejected_writes() {
        let mut backlog = Backlog::new();
        let empty = Arc::clone(backlog.snapshot_revision());
        backlog.clear();
        backlog.push_page(BacklogPage::default());
        backlog.settings.allow = false;
        backlog.push_page(BacklogPage::default());
        assert!(Arc::ptr_eq(&empty, backlog.snapshot_revision()));
        backlog.settings.allow = true;
        backlog.max_pages = 2;
        backlog.push_page(text_page("first"));
        let first = Arc::clone(backlog.snapshot_revision());
        assert!(!Arc::ptr_eq(&empty, &first));
        backlog.push_page(text_page("second"));
        let second_page = Arc::clone(backlog.snapshot_pages().nth(1).unwrap());
        backlog.push_page(text_page("third"));
        assert!(Arc::ptr_eq(&second_page, backlog.snapshot_pages().next().unwrap()));
        assert_eq!(backlog.page(0).unwrap().plain_text(), "second");
        backlog.clear();
        assert!(!Arc::ptr_eq(&empty, backlog.snapshot_revision()));
        let replacement = Backlog::new();
        assert!(!Arc::ptr_eq(replacement.snapshot_revision(), backlog.snapshot_revision()));
        assert!(!Arc::ptr_eq(&empty, replacement.snapshot_revision()));
    }

    #[test]
    fn tag_serialization_matches_document_forms() {
        assert_eq!(
            BacklogTag::Text("こんにちは".into()).to_tag_string(),
            "[print data=\"こんにちは\"]"
        );
        assert_eq!(BacklogTag::LineBreak.to_tag_string(), "[rt]");
        assert_eq!(
            BacklogTag::RubyStart("カピバラ".into()).to_tag_string(),
            "[ruby text=\"カピバラ\"]"
        );
        assert_eq!(BacklogTag::RubyEnd.to_tag_string(), "[/ruby]");
        // font 参数按键排序，输出确定
        let font = BacklogTag::Font(HashMap::from([
            ("size".to_string(), "40".to_string()),
            ("color".to_string(), "FFFFFF".to_string()),
        ]));
        assert_eq!(font.to_tag_string(), "[font color=\"FFFFFF\" size=\"40\"]");
        // 引号与反斜杠转义
        assert_eq!(
            BacklogTag::Text("a\"b\\c".into()).to_tag_string(),
            "[print data=\"a\\\"b\\\\c\"]"
        );
    }

    #[test]
    fn should_store_follows_rp_override_then_write_mode() {
        let mut b = Backlog::new();
        // writebacklog 缺省 0：rp 缺省不入库
        assert!(!b.should_store(None));
        // rp backlog=1 无视 writebacklog
        assert!(b.should_store(Some(1)));
        b.set_write_mode(true);
        assert!(b.should_store(None));
        // rp backlog=0 无视 writebacklog
        assert!(!b.should_store(Some(0)));
    }

    #[test]
    fn push_page_respects_allow_and_caps_pages() {
        let mut b = Backlog::new();
        b.max_pages = 2;
        b.push_page(text_page("p1"));
        b.push_page(text_page("p2"));
        b.push_page(text_page("p3"));
        assert_eq!(b.size(), 2, "超过上限应丢最旧页");
        assert_eq!(b.page(0).unwrap().plain_text(), "p2");
        assert_eq!(b.page(1).unwrap().plain_text(), "p3");

        // 无文本的页不入库
        b.push_page(BacklogPage::default());
        assert_eq!(b.size(), 2);

        // Disabling the built-in UI must not disable script-driven history.
        b.settings.allow = false;
        b.push_page(text_page("p4"));
        assert_eq!(b.size(), 2);
        assert_eq!(b.page(1).unwrap().plain_text(), "p4");

        b.clear();
        assert_eq!(b.size(), 0);
    }

    #[test]
    fn include_font_zero_strips_font_info() {
        let mut b = Backlog::new();
        b.settings.include_font = false;
        let mut page = text_page("hello");
        page.tags.insert(
            0,
            BacklogTag::Font(HashMap::from([("size".to_string(), "20".to_string())])),
        );
        b.push_page(page);
        let stored = b.page(0).unwrap();
        assert!(stored.page_font.is_none(), "includefont=0 不存页首字体");
        assert!(
            !stored.tags.iter().any(|t| matches!(t, BacklogTag::Font(_))),
            "includefont=0 应剥掉页内 font 标签"
        );
    }

    #[test]
    fn reproduction_tags_allfont_controls_page_head_font() {
        let page = BacklogPage {
            page_font: Some(HashMap::from([("size".to_string(), "40".to_string())])),
            tags: vec![
                BacklogTag::Text("あい".into()),
                BacklogTag::LineBreak,
                BacklogTag::Text("うえ".into()),
            ],
            ..Default::default()
        };
        assert_eq!(
            page.reproduction_tags(false),
            vec!["[print data=\"あい\"]", "[rt]", "[print data=\"うえ\"]"]
        );
        assert_eq!(
            page.reproduction_tags(true)[0],
            "[font size=\"40\"]",
            "allfont=1 应附页首 font 标签"
        );
        assert_eq!(page.plain_text(), "あい\nうえ");
    }
}
