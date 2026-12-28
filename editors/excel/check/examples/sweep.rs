//! Check every Excel file under a folder: `cargo run -p excel-check --example sweep -- <folder>` in editors/excel.

fn main() {
    office_package::sweep(excel_check::is_workbook, excel_check::safe_to_edit);
}
