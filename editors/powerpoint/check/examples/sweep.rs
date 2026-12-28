//! Check every PowerPoint file under a folder: `cargo run -p powerpoint-check --example sweep -- <folder>` in editors/powerpoint.

fn main() {
    office_package::sweep(powerpoint_check::is_presentation, powerpoint_check::safe_to_edit);
}
