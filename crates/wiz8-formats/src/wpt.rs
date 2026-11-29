//! Parser for Wizardry 8 `.WPT` level waypoint graphs (nodes + 14-byte corridor edges).
//!
//! Verified byte-exact against all 35 `.WPT` files in `LEVELS.SLF` (e.g. `DEFAULTLEVEL.WPT`:
//! `16 + 10*16 + 19*14 = 442/442` bytes):
//! - Header (16 bytes): `version: i32`, `reserved: i32`, `node_count: i32`, `edge_count: i32`.
//! - Nodes (`node_count * 16` bytes): `flags: u32`, `x: f32`, `y: f32`, `z: f32` (node 0 is dummy origin).
//! - Edges (`edge_count * 14` bytes): `unk0: i16`, `unk1: u16`, `from: u16`, `to: u16`, `distance: f32`, `flags: u16`.

use thiserror::Error;

pub const WPT_HEADER_SIZE: usize = 16;
pub const WPT_NODE_SIZE: usize = 16;
pub const WPT_EDGE_SIZE: usize = 14;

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

#[derive(Debug, Clone, Copy)]
pub struct WptEdge {
    pub from: usize,
    pub to: usize,
    pub distance: f32,
    pub flags: u16,
}

#[derive(Debug, Clone)]
pub struct WptGraph {
    pub version: i32,
    pub edge_count: usize,
    pub nodes: Vec<WptNode>,
    pub edges: Vec<WptEdge>,
}

impl WptGraph {
    /// Parses a Wizardry 8 `.WPT` level waypoint graph including corridor edges.
    pub fn parse(data: &[u8]) -> Result<Self, WptError> {
        if data.len() < WPT_HEADER_SIZE {
            return Err(WptError::TooShort(data.len()));
        }
        let version = i32::from_le_bytes(data[0..4].try_into().unwrap());
        let node_count = i32::from_le_bytes(data[8..12].try_into().unwrap()).max(0) as usize;
        let edge_count = i32::from_le_bytes(data[12..16].try_into().unwrap()).max(0) as usize;

        let edges_offset = WPT_HEADER_SIZE + node_count * WPT_NODE_SIZE;
        if data.len() < edges_offset {
            return Err(WptError::TruncatedNodes {
                count: node_count,
                len: data.len(),
            });
        }

        let mut nodes = Vec::with_capacity(node_count);
        for i in 0..node_count {
            let o = WPT_HEADER_SIZE + i * WPT_NODE_SIZE;
            let flags = u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
            let x = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
            let y = f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap());
            let z = f32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap());
            let pos = if x.is_finite() && y.is_finite() && z.is_finite() {
                [x, y, z]
            } else {
                [0.0, 0.0, 0.0]
            };
            nodes.push(WptNode {
                position: pos,
                flags,
            });
        }

        let mut edges = Vec::with_capacity(edge_count);
        for e in 0..edge_count {
            let o = edges_offset + e * WPT_EDGE_SIZE;
            if o + WPT_EDGE_SIZE > data.len() {
                break;
            }
            let from = u16::from_le_bytes([data[o + 4], data[o + 5]]) as usize;
            let to = u16::from_le_bytes([data[o + 6], data[o + 7]]) as usize;
            let distance = f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap());
            let flags = u16::from_le_bytes([data[o + 12], data[o + 13]]);
            // Skip dummy edge 0 (from == 0 && to == 0) and any out-of-range indices
            if from > 0
                && to > 0
                && from < nodes.len()
                && to < nodes.len()
                && from != to
                && distance.is_finite()
            {
                edges.push(WptEdge {
                    from,
                    to,
                    distance,
                    flags,
                });
            }
        }

        Ok(Self {
            version,
            edge_count,
            nodes,
            edges,
        })
    }

    /// Returns the first non-dummy walkable waypoint node (index 1 if present, else 0).
    pub fn first_valid_node(&self) -> Option<&WptNode> {
        self.nodes.get(1).or_else(|| self.nodes.first())
    }
}
