use std::collections::HashMap;

use cgmath::SquareMatrix;

pub type NodeHandle = u64;

#[derive(Debug, Clone)]
pub struct SceneNode {
    pub parent: Option<NodeHandle>,
    pub children: Vec<NodeHandle>,
    pub local_transform: [[f32; 4]; 4],
}

impl Default for SceneNode {
    fn default() -> Self {
        Self {
            parent: None,
            children: Vec::new(),
            local_transform: cgmath::Matrix4::identity().into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SceneGraph {
    nodes: HashMap<NodeHandle, SceneNode>,
    root: Option<NodeHandle>,
    next_id: u64,
}

impl Default for SceneGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneGraph {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            root: None,
            next_id: 1,
        }
    }

    pub fn create_node(&mut self, parent: Option<NodeHandle>) -> NodeHandle {
        let id = self.next_id;
        self.next_id += 1;

        let node = SceneNode {
            parent,
            ..Default::default()
        };

        if let Some(p) = parent {
            if let Some(parent_node) = self.nodes.get_mut(&p) {
                parent_node.children.push(id);
            }
        } else if self.root.is_none() {
            self.root = Some(id);
        }

        self.nodes.insert(id, node);
        id
    }

    pub fn set_transform(&mut self, handle: NodeHandle, transform: [[f32; 4]; 4]) {
        if let Some(node) = self.nodes.get_mut(&handle) {
            node.local_transform = transform;
        }
    }

    pub fn get_node(&self, handle: NodeHandle) -> Option<&SceneNode> {
        self.nodes.get(&handle)
    }

    pub fn world_transform(&self, handle: NodeHandle) -> [[f32; 4]; 4] {
        let mut transform = cgmath::Matrix4::identity();
        let mut current = Some(handle);
        while let Some(h) = current {
            if let Some(node) = self.nodes.get(&h) {
                let local: cgmath::Matrix4<f32> = node.local_transform.into();
                transform = local * transform;
                current = node.parent;
            } else {
                break;
            }
        }
        transform.into()
    }

    pub fn root(&self) -> Option<NodeHandle> {
        self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_node() {
        let mut sg = SceneGraph::new();
        let n = sg.create_node(None);
        assert_eq!(n, 1);
        assert!(sg.root().is_some());
    }

    #[test]
    fn test_parent_child() {
        let mut sg = SceneGraph::new();
        let parent = sg.create_node(None);
        let child = sg.create_node(Some(parent));
        assert_eq!(sg.get_node(parent).unwrap().children.len(), 1);
        assert_eq!(sg.get_node(parent).unwrap().children[0], child);
    }

    #[test]
    fn test_world_transform_root() {
        use cgmath::Matrix4;
        let mut sg = SceneGraph::new();
        let n = sg.create_node(None);
        sg.set_transform(
            n,
            Matrix4::from_translation(cgmath::Vector3::new(1.0, 2.0, 3.0)).into(),
        );
        let wt = sg.world_transform(n);
        let m: Matrix4<f32> = wt.into();
        assert_eq!(m.w, cgmath::Vector4::new(1.0, 2.0, 3.0, 1.0));
    }

    #[test]
    fn test_world_transform_hierarchy() {
        use cgmath::{Matrix4, Vector3};
        let mut sg = SceneGraph::new();
        let a = sg.create_node(None);
        sg.set_transform(
            a,
            Matrix4::from_translation(Vector3::new(1.0, 0.0, 0.0)).into(),
        );
        let b = sg.create_node(Some(a));
        sg.set_transform(
            b,
            Matrix4::from_translation(Vector3::new(0.0, 2.0, 0.0)).into(),
        );
        let wt = sg.world_transform(b);
        let m: Matrix4<f32> = wt.into();
        assert_eq!(m.w, cgmath::Vector4::new(1.0, 2.0, 0.0, 1.0));
    }

    #[test]
    fn test_default_scene_graph() {
        let sg = SceneGraph::default();
        assert!(sg.root().is_none());
    }
}
