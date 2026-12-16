//! XLSX export for every report. Arial, 14 pt headings, 12 pt body; Indian digit grouping;
//! header block states client, FY, who generated it, when, and the audit-chain head hash.

use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};

#[derive(Clone)]
pub enum Cell {
    T(String),
    M(i64), // paise
    N(i64),
    B(String), // bold text (section heads, totals)
    MB(i64),   // bold money (subtotals)
    MX(i64),   // money that needs attention (non-zero difference)
    E,         // empty
}

pub struct Sheet {
    pub name: String,
    pub title: String,
    pub headers: Vec<String>,
    pub widths: Vec<f64>,
    pub rows: Vec<Vec<Cell>>,
    pub totals: Vec<usize>, // column indexes to total (money columns)
    /// Statement layout (R10): freeze the particulars column and skip the autofilter.
    pub freeze_cols: u16,
}

pub fn xlsx(meta: &[(&str, String)], sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    let mut wb = Workbook::new();
    let body = Format::new().set_font_name("Arial").set_font_size(12);
    let head = Format::new().set_font_name("Arial").set_font_size(14).set_bold();
    let label = Format::new().set_font_name("Arial").set_font_size(12).set_font_color(Color::RGB(0x5A4E54));
    let th = Format::new()
        .set_font_name("Arial")
        .set_font_size(12)
        .set_bold()
        .set_border_bottom(FormatBorder::Medium)
        .set_border_bottom_color(Color::RGB(0xC9590F))
        .set_text_wrap()
        .set_align(FormatAlign::Top);
    let money = Format::new().set_font_name("Arial").set_font_size(12).set_num_format("[>=10000000]##\\,##\\,##\\,##0.00;[>=100000]##\\,##\\,##0.00;##,##0.00");
    let money_t = money.clone().set_bold().set_border_top(FormatBorder::Thin).set_border_bottom(FormatBorder::Double);
    let bold = body.clone().set_bold();
    let money_b = money.clone().set_bold().set_border_top(FormatBorder::Thin);
    let money_x = money.clone().set_bold().set_font_color(Color::RGB(0xB3261E)).set_background_color(Color::RGB(0xFBE9E7));
    let tot_l = Format::new().set_font_name("Arial").set_font_size(12).set_bold().set_border_top(FormatBorder::Thin).set_border_bottom(FormatBorder::Double);
    for s in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(&s.name).map_err(|e| e.to_string())?;
        ws.write_string_with_format(0, 0, &s.title, &head).map_err(|e| e.to_string())?;
        let mut r = 1u32;
        for (k, v) in meta {
            ws.write_string_with_format(r, 0, *k, &label).map_err(|e| e.to_string())?;
            ws.write_string_with_format(r, 1, v, &body).map_err(|e| e.to_string())?;
            r += 1;
        }
        r += 1;
        let hr = r;
        for (i, h) in s.headers.iter().enumerate() {
            ws.write_string_with_format(hr, i as u16, h, &th).map_err(|e| e.to_string())?;
            ws.set_column_width(i as u16, *s.widths.get(i).unwrap_or(&14.0)).map_err(|e| e.to_string())?;
        }
        ws.set_row_height(hr, 32).map_err(|e| e.to_string())?;
        let mut sums = vec![0i64; s.headers.len()];
        for (j, row) in s.rows.iter().enumerate() {
            let rr = hr + 1 + j as u32;
            for (i, c) in row.iter().enumerate() {
                let col = i as u16;
                match c {
                    Cell::T(t) => ws.write_string_with_format(rr, col, t, &body),
                    Cell::M(p) => {
                        sums[i] += p;
                        ws.write_number_with_format(rr, col, *p as f64 / 100.0, &money)
                    }
                    Cell::N(n) => ws.write_number_with_format(rr, col, *n as f64, &body),
                    Cell::B(t) => ws.write_string_with_format(rr, col, t, &bold),
                    Cell::MB(p) => ws.write_number_with_format(rr, col, *p as f64 / 100.0, &money_b),
                    Cell::MX(p) => ws.write_number_with_format(rr, col, *p as f64 / 100.0, &money_x),
                    Cell::E => continue,
                }
                .map_err(|e| e.to_string())?;
            }
        }
        let last = hr + s.rows.len() as u32;
        if !s.rows.is_empty() && s.freeze_cols == 0 {
            ws.autofilter(hr, 0, last, s.headers.len() as u16 - 1).map_err(|e| e.to_string())?;
        }
        if !s.totals.is_empty() {
            let tr = last + 1;
            ws.write_string_with_format(tr, 0, format!("Total ({} rows)", s.rows.len()), &tot_l).map_err(|e| e.to_string())?;
            for i in &s.totals {
                ws.write_number_with_format(tr, *i as u16, sums[*i] as f64 / 100.0, &money_t).map_err(|e| e.to_string())?;
            }
        }
        ws.set_freeze_panes(hr + 1, s.freeze_cols).map_err(|e| e.to_string())?;
        ws.set_landscape();
        ws.set_print_fit_to_pages(1, 0);
        ws.set_repeat_rows(hr, hr).map_err(|e| e.to_string())?;
        ws.set_footer("&L&\"Arial\"&10VoucherFlow&C&\"Arial\"&10Page &P of &N&R&\"Arial\"&10&A");
    }
    wb.save_to_buffer().map_err(|e| e.to_string())
}
