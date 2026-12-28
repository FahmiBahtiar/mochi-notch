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
    if max == 0 {
        return Some(String::new());
    }
    let mut out = String::with_capacity(text.len().min(max.saturating_mul(2)) + 3);
    let mut utf16_len = 0usize;
    let mut space = false;
    let mut truncated = false;
    for c in text.chars() {
        if c.is_whitespace() || c.is_control() {
            space = !out.is_empty();
            continue;
        }
        if is_format_char(c) || c == '\u{2028}' || c == '\u{2029}' || is_private_use(c) {
            continue;
        }
        if space {
            if utf16_len + 1 > max {
                truncated = true;
                break;
            }
            out.push(' ');
            utf16_len += 1;
            space = false;
        }
        let c_units = c.len_utf16();
        if utf16_len + c_units > max {
            truncated = true;
            break;
        }
        out.push(c);
        utf16_len += c_units;
    }
    if truncated {
        let keep = max.saturating_sub(1);
        while utf16_len > keep {
            let Some(popped) = out.pop() else {
                break;
            };
            utf16_len = utf16_len.saturating_sub(popped.len_utf16());
        }
        out.push('\u{2026}'); // '…'
    }
    Some(out)
}
