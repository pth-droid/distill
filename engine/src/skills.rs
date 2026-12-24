//! Embedded visual-synthesis guidance and its fingerprint.
//!
//! These files feed prompts and the analysis fingerprint. They are compiled in
//! so a packaged build has no external dependency on the repository layout.

pub const SKILL_VERSION: &str = "1.1.0";
/// sha256 of "\n".join(sorted visual-synthesis *.md files), as Python computes it.
pub const SKILL_DIGEST: &str =
    "e32032a76c9145a14c9e7d8564c016ac5d5c238399d253ef1d29f17c14786bc6";

const SKILL: &str = include_str!("../../skills/visual-synthesis/SKILL.md");
const SOURCE_GROUNDING: &str =
    include_str!("../../skills/visual-synthesis/references/source-grounding.md");
const LEARNING_DEPTH: &str =
    include_str!("../../skills/visual-synthesis/references/learning-depth.md");
const TRANSCRIPT_ANALYSIS: &str =
    include_str!("../../skills/visual-synthesis/references/transcript-analysis.md");
const VISUAL_SELECTION: &str =
    include_str!("../../skills/visual-synthesis/references/visual-selection.md");
const LECTURE_SKILL: &str = include_str!("../../skills/lecture-slides/SKILL.md");
const FIGURE_SKILL: &str = include_str!("../../skills/process-figures/SKILL.md");
/// The digest of a document (paper-profile T7). No other source uses it.
const PAPER_DIGEST_SKILL: &str = include_str!("../../skills/paper-digest/SKILL.md");

pub fn instructions(stage: &str) -> String {
    // The screen pass (video-analysis F4) has its own short instruction (`screen_additions::INSTRUCTION`)
    // and needs none of the guidance for reading a transcript.
    // So has a rewrite of a few texts (`ask_ai::INSTRUCTION`).
    if stage == "screen" || stage == "ask" {
        return String::new();
    }
    if stage == "digest" {
        return PAPER_DIGEST_SKILL.replace("\r\n", "\n");
    }
    if stage == "lecture" || stage == "added" {
        return [LECTURE_SKILL, SOURCE_GROUNDING, LEARNING_DEPTH]
            .join("\n\n")
            .replace("\r\n", "\n");
    }
    if stage == "figures" {
        return [FIGURE_SKILL, SOURCE_GROUNDING, LEARNING_DEPTH]
            .join("\n\n")
            .replace("\r\n", "\n");
    }
    let mut files = vec![SKILL, SOURCE_GROUNDING, LEARNING_DEPTH];
    if stage == "presentation" {
        files.push(VISUAL_SELECTION);
    } else {
        files.push(TRANSCRIPT_ANALYSIS);
    }
    files.join("\n\n").replace("\r\n", "\n")
}
