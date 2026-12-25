//! What `unicode-width`, by which ratatui lays out, takes the same words and signs for. Built by run.sh as an example.
use unicode_width::UnicodeWidthStr;
fn main() {
    println!("# unicode-width");
    for w in ["आज्ञा", "कार्यरत", "परिणाम", "प्रश्न", "निर्देश", "इतिहास", "यंत्र", "कोष", "उपयोग"] {
        println!("{w} {}", w.width());
    }
    let wide: Vec<_> = "▸▹⊕⊗×❯›▾▐█▌▏☐☑╭╮╰╯│─┄↻⋯".chars().map(|c| c.to_string()).filter(|c| c.width() != 1).collect();
    println!("signs not one cell: {wide:?}");
}
