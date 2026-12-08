//! The retirement sheet contract; keep identical to the terminal parser.
use calamine::{open_workbook_auto, Data, Reader};
use std::{collections::BTreeSet, path::Path};

pub const MAX_BYTES: u64 = 32 * 1024 * 1024;
pub fn supported(name: &str) -> bool {
    matches!(
        Path::new(name)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "xlsx" | "xls" | "csv" | "txt"
    )
}
fn header(s: &str) -> bool {
    matches!(
        s.trim()
            .trim_start_matches('\u{feff}')
            .replace('_', "")
            .to_lowercase()
            .as_str(),
        "songno" | "编号" | "歌曲编号"
    )
}
fn collect(rows: Vec<Vec<String>>, out: &mut BTreeSet<String>) -> Result<(), String> {
    let mut column = None;
    for row in rows
        .into_iter()
        .filter(|row| row.iter().any(|v| !v.trim().is_empty()))
    {
        let columns: Vec<_> = row
            .iter()
            .enumerate()
            .filter(|(_, v)| header(v))
            .map(|(i, _)| i)
            .collect();
        if !columns.is_empty() {
            if columns.len() != 1 {
                return Err("编号表存在多个歌曲编号列".into());
            }
            column = Some(columns[0]);
            continue;
        }
        if column.is_none() && row.len() > 1 {
            return Err("多列表格必须包含 song_no 或歌曲编号表头".into());
        }
        let value = row
            .get(column.unwrap_or(0))
            .map(String::as_str)
            .unwrap_or("")
            .trim()
            .trim_start_matches('\u{feff}');
        if value.is_empty() {
            continue;
        }
        if value.len() > 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("歌曲编号必须为 1–64 位字母、数字、下划线或连字符；请检查编号列".into());
        }
        out.insert(value.to_string());
        if out.len() > 100_000 {
            return Err("单个下架包最多包含 100000 个编号".into());
        }
    }
    Ok(())
}
pub fn parse(path: &Path) -> Result<Vec<String>, String> {
    if !supported(&path.to_string_lossy()) {
        return Err("不支持的编号表格式".into());
    }
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX_BYTES {
        return Err("编号表不能超过 32 MB".into());
    }
    let ext = path
        .extension()
        .unwrap()
        .to_string_lossy()
        .to_ascii_lowercase();
    let mut out = BTreeSet::new();
    if matches!(ext.as_str(), "csv" | "txt") {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let first = text.lines().find(|v| !v.trim().is_empty()).unwrap_or("");
        let delimiter = if first.contains('\t') {
            b'\t'
        } else if first.contains('|') {
            b'|'
        } else {
            b','
        };
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(delimiter)
            .from_reader(text.as_bytes());
        let rows = reader
            .records()
            .map(|r| {
                r.map(|r| r.iter().map(str::to_string).collect())
                    .map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        collect(rows, &mut out)?;
    } else {
        let mut book = open_workbook_auto(path).map_err(|e| e.to_string())?;
        for sheet in book.sheet_names().to_owned() {
            let range = book.worksheet_range(&sheet).map_err(|e| e.to_string())?;
            let formulas = book.worksheet_formula(&sheet).map_err(|e| e.to_string())?;
            if formulas.cells().any(|(_, _, v)| !v.is_empty()) {
                return Err("下架编号表不能包含公式，请粘贴为数值后上传".into());
            }
            let rows = range
                .rows()
                .map(|row| {
                    row.iter()
                        .map(|cell| match cell {
                            Data::Empty => String::new(),
                            Data::String(v) => v.clone(),
                            Data::Int(v) => v.to_string(),
                            Data::Float(v)
                                if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e15 =>
                            {
                                format!("{v:.0}")
                            }
                            _ => "!invalid-cell!".into(),
                        })
                        .collect()
                })
                .collect();
            collect(rows, &mut out)?;
        }
    }
    if out.is_empty() {
        return Err("编号表没有有效的歌曲编号".into());
    }
    Ok(out.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retirement_text_contract() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("numbers.csv");
        for text in [
            "\u{feff}song_no,name\n60000297,one\n60000297,two",
            "name,song_no\n\"a,b\",60000297",
            "60000297\n60000297",
            "name\tsongNo\na\t60000297",
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(parse(&path).unwrap(), vec!["60000297"]);
        }
        for text in [
            "song_no\n",
            "song_no\n../../video",
            "song_no\n1.5",
            "name,id\none,60000297",
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(parse(&path).is_err());
        }
    }
    #[test]
    #[ignore = "User supplied sheet; set RETIREMENT_SHEET to run"]
    fn retirement_user_sheet() {
        assert_eq!(
            parse(Path::new(&std::env::var("RETIREMENT_SHEET").unwrap())).unwrap(),
            vec!["60000297"]
        );
    }
}
