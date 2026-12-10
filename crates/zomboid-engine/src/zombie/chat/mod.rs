//! `zombie.chat`: chat channels, messages, settings, tabs, and range rules
//! (all 22 classes in `zombie.chat` and `zombie.chat.defaultChats`).

/// zombie.chat.ChatMode
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatMode {
    ServerMultiPlayer,
    ClientMultiPlayer,
    SinglePlayer,
}

/// zombie.chat.ChatSettings
#[derive(Clone, Debug, PartialEq)]
pub struct ChatSettings {
    pub bold: bool,
    pub font_color: [f32; 4],
    pub show_author: bool,
    pub show_chat_title: bool,
    pub show_timestamp: bool,
    pub unique: bool,
    pub allow_colors: bool,
    pub allow_fonts: bool,
    pub allow_bbcode: bool,
    pub equalize_line_heights: bool,
    pub show_author_prefix: bool,
    pub range: f32,
    pub zombie_attraction_range: f32,
    pub use_custom_font_size: bool,
}

impl Default for ChatSettings {
    fn default() -> Self {
        Self {
            bold: true,
            font_color: [1.0, 1.0, 1.0, 1.0],
            show_author: true,
            show_chat_title: false,
            show_timestamp: true,
            unique: true,
            allow_colors: false,
            allow_fonts: false,
            allow_bbcode: false,
            equalize_line_heights: true,
            show_author_prefix: true,
            range: -1.0,
            zombie_attraction_range: -1.0,
            use_custom_font_size: false,
        }
    }
}

/// zombie.chat.ChatMessage
#[derive(Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub author: String,
    pub text: String,
    pub text_color: [f32; 4],
    pub datetime_ms: i64,
    pub radio_channel: i32,
    pub server_alert: bool,
    pub server_author: bool,
    pub over_head_speech: bool,
    pub custom_tag: Option<String>,
}

impl ChatMessage {
    /// zombie.chat.ChatMessage.getAuthor
    pub fn get_author(&self) -> &str {
        &self.author
    }

    /// zombie.chat.ChatMessage.getText
    pub fn get_text(&self) -> &str {
        &self.text
    }

    /// zombie.chat.ChatMessage.setText
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
    }
}

/// zombie.chat.ServerChatMessage
#[derive(Clone, Debug, PartialEq)]
pub struct ServerChatMessage {
    pub base: ChatMessage,
}

impl ServerChatMessage {
    pub fn get_author(&self) -> &str {
        "Server"
    }
}

/// zombie.chat.ChatTab
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatTab {
    pub id: i16,
    pub title_id: String,
    pub contained_chats: Vec<i32>,
}

/// zombie.chat.ChatElementOwner
pub trait ChatElementOwner {
    fn get_x(&self) -> f32;
    fn get_y(&self) -> f32;
    fn get_z(&self) -> f32;
}

/// zombie.chat.ChatElement
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatElement {
    pub history_val: f32,
    pub say_line: Option<String>,
    pub speaking: bool,
}

impl ChatElement {
    /// zombie.chat.ChatElement.addChatLine
    pub fn add_chat_line(&mut self, msg: impl Into<String>) {
        self.say_line = Some(msg.into());
        self.speaking = true;
    }

    /// zombie.chat.ChatElement.clear
    pub fn clear(&mut self) {
        self.say_line = None;
        self.speaking = false;
    }
}

/// zombie.chat.NineGridTexture
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NineGridTexture {
    pub outer: i32,
    pub base_name: String,
}

/// zombie.chat.WhisperChatCreation
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WhisperChatCreation {
    pub dest_player_name: String,
    pub messages: Vec<String>,
}

/// All 10 concrete chat channel types in `zombie.chat.defaultChats`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DefaultChatKind {
    /// zombie.chat.defaultChats.AdminChat
    AdminChat,
    /// zombie.chat.defaultChats.FactionChat
    FactionChat,
    /// zombie.chat.defaultChats.GeneralChat
    GeneralChat,
    /// zombie.chat.defaultChats.RadioChat
    RadioChat,
    /// zombie.chat.defaultChats.RangeBasedChat
    RangeBasedChat,
    /// zombie.chat.defaultChats.SafehouseChat
    SafehouseChat,
    /// zombie.chat.defaultChats.SayChat
    SayChat,
    /// zombie.chat.defaultChats.ServerChat
    ServerChat,
    /// zombie.chat.defaultChats.ShoutChat
    ShoutChat,
    /// zombie.chat.defaultChats.WhisperChat
    WhisperChat,
}

impl DefaultChatKind {
    /// Default range (tiles) matching PZ's `defaultChats` classes (`-1.0` = global).
    pub const fn default_range(self) -> f32 {
        match self {
            Self::SayChat => 30.0,
            Self::ShoutChat => 60.0,
            Self::WhisperChat => 2.0,
            Self::RadioChat => 15.0,
            _ => -1.0,
        }
    }
}

/// zombie.chat.ChatBase
#[derive(Clone, Debug, PartialEq)]
pub struct ChatBase {
    pub id: i32,
    pub kind: DefaultChatKind,
    pub mode: ChatMode,
    pub settings: ChatSettings,
    pub messages: Vec<ChatMessage>,
}

impl ChatBase {
    /// zombie.chat.ChatBase.new
    pub fn new(id: i32, kind: DefaultChatKind, mode: ChatMode) -> Self {
        let settings = ChatSettings {
            range: kind.default_range(),
            ..Default::default()
        };
        Self {
            id,
            kind,
            mode,
            settings,
            messages: Vec::new(),
        }
    }

    /// zombie.chat.ChatBase.getRange
    pub fn get_range(&self) -> f32 {
        self.settings.range
    }

    /// zombie.chat.ChatBase.showMessage
    pub fn show_message(&mut self, msg: ChatMessage) {
        self.messages.push(msg);
    }
}

/// zombie.chat.ChatUtility
pub struct ChatUtility;

impl ChatUtility {
    /// zombie.chat.ChatUtility.getDistance
    pub fn get_distance(a: (f32, f32), b: (f32, f32)) -> f32 {
        (a.0 - b.0).hypot(a.1 - b.1)
    }

    /// zombie.chat.ChatUtility.parseStringForChatLog
    pub fn parse_string_for_chat_log(s: &str) -> String {
        s.replace('\n', " ").trim().to_owned()
    }
}

/// zombie.chat.ChatManager
#[derive(Clone, Debug, Default)]
pub struct ChatManager {
    pub tabs: Vec<ChatTab>,
    pub chats: Vec<ChatBase>,
}

impl ChatManager {
    /// zombie.chat.ChatManager.isEnabled
    pub fn is_enabled(&self) -> bool {
        !self.chats.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_channels_ranges_and_formatting() {
        let mut say = ChatBase::new(1, DefaultChatKind::SayChat, ChatMode::SinglePlayer);
        assert_eq!(say.get_range(), 30.0);
        assert_eq!(DefaultChatKind::ShoutChat.default_range(), 60.0);
        assert_eq!(DefaultChatKind::WhisperChat.default_range(), 2.0);
        say.show_message(ChatMessage {
            author: "Taylor".into(),
            text: ChatUtility::parse_string_for_chat_log("  hello\nworld  "),
            text_color: [1.0; 4],
            datetime_ms: 0,
            radio_channel: -1,
            server_alert: false,
            server_author: false,
            over_head_speech: true,
            custom_tag: None,
        });
        assert_eq!(say.messages[0].get_text(), "hello world");
        assert!((ChatUtility::get_distance((0.0, 0.0), (3.0, 4.0)) - 5.0).abs() < 1e-6);
    }
}
