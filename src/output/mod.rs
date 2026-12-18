//! Strict XML serialization and system clipboard output adapters.

pub mod clipboard;
pub mod git_xml;
pub mod summary_xml;
mod xml_escape;
pub mod xml_writer;

pub use clipboard::{ClipboardError, ClipboardWriter, SystemClipboard, copy_to_clipboard};
pub use git_xml::{render_git_context_xml, render_git_context_xml_for_mode};
pub use summary_xml::{XmlRenderOptions, render_xml_header_sections};
pub use xml_writer::{
    XmlWriteError, file_xml_wrapper_fragments, render_selected_file_xml, render_strict_xml,
    render_strict_xml_with_options, render_xml_structure_envelope,
};
