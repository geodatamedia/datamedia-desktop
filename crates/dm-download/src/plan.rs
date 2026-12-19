use crate::error::DownloadError;

/// 半开区间 `[start, end)`，单位是字节。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

impl ByteRange {
    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }
}

/// 合并重叠或紧挨着的区间。输入可以乱序。空区间会被丢掉。
pub fn merge_ranges(mut ranges: Vec<ByteRange>) -> Vec<ByteRange> {
    ranges.retain(|range| range.end > range.start);
    ranges.sort_by_key(|range| (range.start, range.end));
    let mut merged: Vec<ByteRange> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut() {
            if range.start <= last.end {
                last.end = last.end.max(range.end);
                continue;
            }
        }
        merged.push(range);
    }
    merged
}

/// 文件里还没写完的区间。`done` 必须落在 `0..total`。
pub fn uncovered(total: u64, done: &[ByteRange]) -> Vec<ByteRange> {
    let merged = merge_ranges(done.to_vec());
    let mut gaps = Vec::new();
    let mut cursor = 0u64;
    for range in merged {
        if range.start > cursor {
            gaps.push(ByteRange {
                start: cursor,
                end: range.start,
            });
        }
        cursor = cursor.max(range.end);
    }
    if cursor < total {
        gaps.push(ByteRange {
            start: cursor,
            end: total,
        });
    }
    gaps
}

/**
 * 按 aria2 的 `--split` 和 `--min-split-size` 规划请求。
 * 剩余字节不够两段最小长度时只用一条连接。已经写完的区间不会再请求。
 */
pub fn plan_segments(
    total: u64,
    min_split: u64,
    max_connections: usize,
    done: &[ByteRange],
) -> Result<Vec<ByteRange>, DownloadError> {
    if min_split == 0 || max_connections == 0 {
        return Err(DownloadError::InvalidConfig("分段参数必须大于 0".into()));
    }
    for range in done {
        if range.end < range.start || range.end > total {
            return Err(DownloadError::Message("续传记录超出文件范围".into()));
        }
    }
    let gaps = uncovered(total, done);
    let remaining: u64 = gaps.iter().map(|range| range.len()).sum();
    if remaining == 0 {
        return Ok(Vec::new());
    }
    let connections = if remaining <= min_split {
        1
    } else {
        (remaining / min_split).clamp(1, max_connections as u64) as usize
    };
    let base = remaining / connections as u64;
    let mut leftover = remaining;
    let mut gap_index = 0usize;
    let mut pos = gaps[0].start;
    let mut planned = Vec::new();
    for index in 0..connections {
        let want = if index + 1 == connections {
            leftover
        } else {
            base
        };
        let mut need = want;
        while need > 0 {
            if gap_index >= gaps.len() {
                return Err(DownloadError::Message("分段计算失败".into()));
            }
            if pos < gaps[gap_index].start {
                pos = gaps[gap_index].start;
            }
            if pos >= gaps[gap_index].end {
                gap_index += 1;
                if gap_index < gaps.len() {
                    pos = gaps[gap_index].start;
                }
                continue;
            }
            let take = (gaps[gap_index].end - pos).min(need);
            planned.push(ByteRange {
                start: pos,
                end: pos + take,
            });
            pos += take;
            need -= take;
            leftover -= take;
        }
    }
    if leftover != 0 {
        return Err(DownloadError::Message("分段计算失败".into()));
    }
    Ok(planned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_overlapping_ranges() {
        let merged = merge_ranges(vec![
            ByteRange { start: 10, end: 20 },
            ByteRange { start: 0, end: 12 },
            ByteRange { start: 40, end: 40 },
        ]);
        assert_eq!(
            merged,
            vec![
                ByteRange { start: 0, end: 20 },
            ]
        );
    }

    #[test]
    fn plans_four_segments_and_skips_done() {
        let total = 32 * 1024 * 1024;
        let min_split = 8 * 1024 * 1024;
        let planned = plan_segments(total, min_split, 4, &[]).unwrap();
        assert_eq!(planned.len(), 4);
        assert_eq!(planned[0].start, 0);
        assert_eq!(planned[3].end, total);

        let done = [ByteRange {
            start: 0,
            end: min_split,
        }];
        let remaining = plan_segments(total, min_split, 4, &done).unwrap();
        assert_eq!(remaining[0].start, min_split);
        assert!(remaining.iter().all(|range| range.start >= min_split));
    }

    #[test]
    fn small_file_uses_one_connection() {
        let planned = plan_segments(1000, 8 * 1024 * 1024, 4, &[]).unwrap();
        assert_eq!(planned, vec![ByteRange { start: 0, end: 1000 }]);
    }
}
