use thiserror::Error;

pub const WPT_HEADER_SIZE: usize = 36;
pub const WPT_NODE_SIZE: usize = 16;

#[derive(Debug, Error)]
pub enum WptError {
    #[error("WPT buffer too short ({0} bytes)")]
    TooShort(usize),
    #[error("WPT node count ({count}) exceeds buffer length ({len})")]
    TruncatedNodes { count: usize, len: usize },
}

#[derive(Debug, Clone, Copy)]
pub struct WptNode {
    pub position: [f32; 3],
    pub flags: u32,
}

#[derive(Debug, Clone)]
pub struct WptGraph {
    pub version: i32,
    pub edge_count: usize,
    pub nodes: Vec<WptNode>,
}

impl WptGraph {
    /// Parses a Wizardry 8 `.WPT` level waypoint file (36-byte header + 16-byte nodes).
    pub fn parse(data: &[u8]) -> Result<Self, WptError> {
        if data.len() < WPT_HEADER_SIZE {
            return Err(WptError::TooShort(data.len()));
        }
        let version = i32::from_le_bytes(data[0..4].try_into().unwrap());
        let node_count = i32::from_le_bytes(data[8..12].try_into().unwrap()).max(0) as usize;
        let edge_count = i32::from_le_bytes(data[12..16].try_into().unwrap()).max(0) as usize;

        let needed = WPT_HEADER_SIZE + node_count * WPT_NODE_SIZE;
        if data.len() < needed {
            return Err(WptError::TruncatedNodes {
                count: node_count,
                len: data.len(),
            });
        }

        let mut nodes = Vec::with_capacity(node_count);
        for i in 0..node_count {
            let o = WPT_HEADER_SIZE + i * WPT_NODE_SIZE;
            let x = f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
            let y = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
            let z = f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap());
            let flags = u32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap());
            if x.is_finite() && y.is_finite() && z.is_finite() {
                nodes.push(WptNode {
                    position: [x, y, z],
                    flags,
                });
            }
        }

        Ok(Self {
            version,
            edge_count,
            nodes,
        })
    }
}
