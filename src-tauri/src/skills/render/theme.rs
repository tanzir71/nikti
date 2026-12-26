pub const BACKGROUND_HEX: &str = "111713";
pub const SURFACE_HEX: &str = "18201D";
pub const HEADER_HEX: &str = "24302C";
pub const BORDER_HEX: &str = "3B4741";
pub const TEXT_HEX: &str = "F3F4F6";
pub const MUTED_HEX: &str = "8F9993";
pub const ACCENT_HEX: &str = "59BE97";
pub const ACCENT_SOFT_HEX: &str = "B8EED8";
pub const WARNING_HEX: &str = "B49C74";

pub const BACKGROUND_RGB: [u8; 3] = [17, 23, 19];
pub const BORDER_RGB: [u8; 3] = [59, 71, 65];
pub const HEADER_RGB: u32 = 0x24302C;
pub const HEADER_RGB_COMPONENTS: [u8; 3] = [36, 48, 44];
pub const TEXT_RGB: [u8; 3] = [243, 244, 246];
pub const PDF_INK_RGB: [u8; 3] = [24, 32, 29];
pub const ACCENT_RGB: [u8; 3] = [89, 190, 151];
pub const ACCENT_SOFT_RGB: [u8; 3] = [184, 238, 216];

pub const PRINT_PAPER_RGB: [u8; 3] = [255, 255, 255];
pub const PRINT_INK_RGB: [u8; 3] = [22, 25, 26];
pub const PRINT_INK2_RGB: [u8; 3] = [74, 82, 87];
pub const PRINT_MUTED_RGB: [u8; 3] = [95, 103, 108];
pub const PRINT_RULE_RGB: [u8; 3] = [217, 221, 223];
pub const PRINT_RULE_STRONG_RGB: [u8; 3] = [154, 161, 166];
pub const PRINT_BAND_RGB: [u8; 3] = [245, 246, 246];
pub const PRINT_ACCENT_TEXT_RGB: [u8; 3] = [0, 117, 79];
pub const PRINT_ACCENT_MARK_RGB: [u8; 3] = [11, 138, 98];
pub const PRINT_PRIOR_PERIOD_RGB: [u8; 3] = [170, 179, 184];
pub const PRINT_WARNING_RGB: [u8; 3] = [154, 103, 0];

pub const PDF_TITLE_SIZE: f32 = 15.0;
pub const PDF_HEADING_SIZE: f32 = 11.0;
pub const PDF_BODY_SIZE: f32 = 8.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_frontend_theme_stays_in_sync() {
        let generated = include_str!("../../../../src/lib/theme.generated.ts");
        for value in [
            BACKGROUND_HEX,
            SURFACE_HEX,
            HEADER_HEX,
            BORDER_HEX,
            TEXT_HEX,
            MUTED_HEX,
            ACCENT_HEX,
            ACCENT_SOFT_HEX,
            WARNING_HEX,
        ] {
            assert!(
                generated.contains(value),
                "missing shared theme token {value}"
            );
        }
    }
}
