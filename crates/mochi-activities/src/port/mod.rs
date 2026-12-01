//! Pure activity request parsing, CLI command building, and AI agent hook translation.

#![forbid(unsafe_code)]

mod command;
mod hooks;
#[cfg(test)]
mod tests;

pub use command::{
    ActivityOp, ActivityState, ParsedActivityRequest, build_activity_command,
    parse_activity_request,
};
pub use hooks::{
    HookTranslation, agent_hook_project_name, agent_hook_setup, agent_hook_title,
    translate_agent_hook,
};

const MAX_TITLE: usize = 60;
const MAX_TEXT: usize = 120;

fn is_format_char(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

fn is_private_use(c: char) -> bool {
    let u = c as u32;
    matches!(u, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD)
}

pub(super) fn clean_text(text: Option<&str>, max: usize) -> Option<String> {
    let text = text?;
    let mut units: Vec<u16> = Vec::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() || c.is_control() {
            space = !units.is_empty();
            continue;
        }
        if is_format_char(c) || c == '\u{2028}' || c == '\u{2029}' || is_private_use(c) {
            continue;
        }
        if space {
            units.push(b' ' as u16);
        }
        space = false;
        let mut buf = [0u16; 2];
        units.extend_from_slice(c.encode_utf16(&mut buf));
    }
    if units.len() > max {
        let prev = units[max - 2];
        let cut = if (0xD800..=0xDBFF).contains(&prev) {
            max - 2
        } else {
            max - 1
        };
        units.truncate(cut);
        units.push(0x2026); // '…'
    }
    Some(String::from_utf16_lossy(&units))
}
