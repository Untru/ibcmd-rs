//! Ordered claims for positive, disjoint physical ranges.
//!
//! The AVL tree uses stable arena handles instead of individually allocated
//! nodes. The handle's ordinal is also the claim's insertion order, which
//! fixes the diagnostic if a malformed candidate intersects several claims.

use std::{collections::TryReserveError, num::NonZeroUsize};

use super::{ReaderError, reader_allocation};

type NodeId = NonZeroUsize;
type Link = Option<NodeId>;

#[cfg_attr(test, derive(Clone, Debug, Eq, PartialEq))]
struct ClaimNode {
    start: u64,
    end: u64,
    owner: u64,
    left: Link,
    right: Link,
    height: usize,
}

#[derive(Default)]
pub(super) struct ClaimIndex {
    nodes: Vec<ClaimNode>,
    root: Link,
}

impl ClaimIndex {
    pub(super) fn with_initial(start: u64, end: u64, owner: u64) -> Result<Self, ReaderError> {
        let mut index = Self::default();
        index.insert_unchecked(start, end, owner)?;
        Ok(index)
    }

    pub(super) fn ensure_unclaimed(&self, address: u64, end: u64) -> Result<(), ReaderError> {
        let Some(id) = self.first_conflict(self.root, address, end) else {
            return Ok(());
        };
        let conflict = self.node(id);
        if address == conflict.start {
            return Err(ReaderError::RepeatedAddress {
                address,
                claimed_by: conflict.owner,
            });
        }
        Err(ReaderError::Overlap {
            address,
            end,
            conflicting_address: conflict.start,
            conflicting_end: conflict.end,
        })
    }

    // Only descend into subtrees that could contain an intersection. Since
    // stored intervals are disjoint, disjoint queries need one tree descent;
    // a query intersecting k intervals visits O(log n + k) nodes.
    fn first_conflict(&self, root: Link, address: u64, end: u64) -> Link {
        let id = root?;
        let node = self.node(id);
        if node.end <= address {
            return self.first_conflict(node.right, address, end);
        }
        if end <= node.start {
            return self.first_conflict(node.left, address, end);
        }

        let mut first = id;
        if let Some(left) = self.first_conflict(node.left, address, end) {
            first = first.min(left);
        }
        if let Some(right) = self.first_conflict(node.right, address, end) {
            first = first.min(right);
        }
        Some(first)
    }

    // Callers validate non-overlap before insertion, including range and
    // stream bounds. Reservation is the only fallible operation in this tree.
    pub(super) fn insert_unchecked(
        &mut self,
        start: u64,
        end: u64,
        owner: u64,
    ) -> Result<(), ReaderError> {
        self.insert_with_reserve(start, end, owner, |nodes| nodes.try_reserve(1))
    }

    fn insert_with_reserve(
        &mut self,
        start: u64,
        end: u64,
        owner: u64,
        reserve: impl FnOnce(&mut Vec<ClaimNode>) -> Result<(), TryReserveError>,
    ) -> Result<(), ReaderError> {
        debug_assert!(start < end);
        // No links, heights or claim ordinals may be changed before this
        // succeeds. The subsequent append and rotations cannot allocate.
        reserve(&mut self.nodes)
            .map_err(|error| reader_allocation("CF interval claim index", error))?;
        debug_assert!(self.nodes.capacity() > self.nodes.len());
        self.nodes.push(ClaimNode {
            start,
            end,
            owner,
            left: None,
            right: None,
            height: 1,
        });
        let id = NodeId::new(self.nodes.len()).expect("successful node append");
        self.root = Some(self.insert_at(self.root, id, start));
        Ok(())
    }

    fn node(&self, id: NodeId) -> &ClaimNode {
        &self.nodes[id.get() - 1]
    }

    fn node_mut(&mut self, id: NodeId) -> &mut ClaimNode {
        &mut self.nodes[id.get() - 1]
    }

    fn height(&self, link: Link) -> usize {
        link.map_or(0, |id| self.node(id).height)
    }

    fn update_height(&mut self, id: NodeId) {
        let node = self.node(id);
        let height = 1 + self.height(node.left).max(self.height(node.right));
        self.node_mut(id).height = height;
    }

    fn insert_at(&mut self, root: Link, id: NodeId, start: u64) -> NodeId {
        let Some(root) = root else {
            return id;
        };
        if start < self.node(root).start {
            let child = self.insert_at(self.node(root).left, id, start);
            self.node_mut(root).left = Some(child);
        } else {
            debug_assert!(start > self.node(root).start);
            let child = self.insert_at(self.node(root).right, id, start);
            self.node_mut(root).right = Some(child);
        }
        self.rebalance(root)
    }

    fn rebalance(&mut self, root: NodeId) -> NodeId {
        self.update_height(root);
        let node = self.node(root);
        let left_height = self.height(node.left);
        let right_height = self.height(node.right);
        if left_height > right_height + 1 {
            let left = node.left.expect("left-heavy AVL node");
            let child = self.node(left);
            if self.height(child.right) > self.height(child.left) {
                let new_left = self.rotate_left(left);
                self.node_mut(root).left = Some(new_left);
            }
            self.rotate_right(root)
        } else if right_height > left_height + 1 {
            let right = node.right.expect("right-heavy AVL node");
            let child = self.node(right);
            if self.height(child.left) > self.height(child.right) {
                let new_right = self.rotate_right(right);
                self.node_mut(root).right = Some(new_right);
            }
            self.rotate_left(root)
        } else {
            root
        }
    }

    fn rotate_left(&mut self, root: NodeId) -> NodeId {
        let pivot = self.node(root).right.expect("right rotation pivot");
        self.node_mut(root).right = self.node(pivot).left;
        self.node_mut(pivot).left = Some(root);
        self.update_height(root);
        self.update_height(pivot);
        pivot
    }

    fn rotate_right(&mut self, root: NodeId) -> NodeId {
        let pivot = self.node(root).left.expect("left rotation pivot");
        self.node_mut(root).left = self.node(pivot).right;
        self.node_mut(pivot).right = Some(root);
        self.update_height(root);
        self.update_height(pivot);
        pivot
    }
}

#[cfg(test)]
mod tests {
    use super::{ClaimIndex, Link};
    use crate::reader::ReaderError;
    use ibcmd_core::storage::StorageBuildError;

    #[test]
    fn claim_index_reservation_failure_preserves_claims() {
        let mut index = ClaimIndex::default();
        for (start, end, owner) in [(40, 50, 4), (0, 10, 0), (20, 30, 2), (60, 70, 6)] {
            let previous_nodes = index.nodes.clone();
            let previous_root = index.root;
            let previous_error = index.ensure_unclaimed(0, 100);
            let error = index
                .insert_with_reserve(start, end, owner, |nodes| nodes.try_reserve(usize::MAX))
                .unwrap_err();
            assert!(matches!(
                error,
                ReaderError::Storage(StorageBuildError::AllocationFailed {
                    resource: "CF interval claim index",
                    ..
                })
            ));
            assert_eq!(index.nodes, previous_nodes);
            assert_eq!(index.root, previous_root);
            assert_eq!(index.ensure_unclaimed(0, 100), previous_error);
            assert_eq!(index.ensure_unclaimed(start, end), Ok(()));
            index.insert_unchecked(start, end, owner).unwrap();
            assert_eq!(
                index.ensure_unclaimed(start, end),
                Err(ReaderError::RepeatedAddress {
                    address: start,
                    claimed_by: owner,
                })
            );
        }
    }

    fn check_tree(
        index: &ClaimIndex,
        root: Link,
        lower: u64,
        upper: u64,
        seen: &mut [bool],
    ) -> usize {
        let Some(id) = root else {
            return 0;
        };
        assert!(!std::mem::replace(&mut seen[id.get() - 1], true));
        let node = index.node(id);
        assert!(lower <= node.start && node.start < node.end && node.end <= upper);
        let left = check_tree(index, node.left, lower, node.start, seen);
        let right = check_tree(index, node.right, node.end, upper, seen);
        assert!(left.abs_diff(right) <= 1);
        assert_eq!(node.height, 1 + left.max(right));
        node.height
    }

    #[test]
    fn claim_index_stays_balanced_for_large_ordered_and_permuted_claims() {
        const COUNT: usize = 65_536;
        let orders: [fn(usize) -> usize; 3] =
            [|n| n, |n| COUNT - 1 - n, |n| n.wrapping_mul(40_511) % COUNT];
        for order in orders {
            let mut index = ClaimIndex::default();
            for ordinal in 0..COUNT {
                let start = order(ordinal) as u64 * 4;
                index.ensure_unclaimed(start, start + 2).unwrap();
                index
                    .insert_unchecked(start, start + 2, ordinal as u64)
                    .unwrap();
            }
            let mut seen = vec![false; COUNT];
            let height = check_tree(&index, index.root, 0, u64::MAX, &mut seen);
            assert!(seen.into_iter().all(|visited| visited));
            assert!(height <= 2 * (COUNT + 1).ilog2() as usize);

            // Ensure rotations did not change the earliest insertion or the
            // owner of any claim, including fragmented physical placement.
            for ordinal in 0..COUNT {
                let start = order(ordinal) as u64 * 4;
                assert_eq!(index.ensure_unclaimed(start + 2, start + 4), Ok(()));
                assert_eq!(
                    index.ensure_unclaimed(start, start + 1),
                    Err(ReaderError::RepeatedAddress {
                        address: start,
                        claimed_by: ordinal as u64,
                    })
                );
            }
            let first_start = order(0) as u64 * 4;
            let expected = if first_start == 0 {
                ReaderError::RepeatedAddress {
                    address: 0,
                    claimed_by: 0,
                }
            } else {
                ReaderError::Overlap {
                    address: 0,
                    end: COUNT as u64 * 4,
                    conflicting_address: first_start,
                    conflicting_end: first_start + 2,
                }
            };
            assert_eq!(index.ensure_unclaimed(0, COUNT as u64 * 4), Err(expected));
        }
    }
}
