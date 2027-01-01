//! Batch insertion. A branch stores the maximum (key, record) of each child.
//! Route sorted runs down the old tree, then splice the resulting maxima
//! back into each parent. The source pages stay immutable throughout.

use super::{
    BRANCH_HEADER, ENTRY_BYTES, FLAG_LEAF, FLAG_ROOT, LEAF_HEADER, NONE, Tree, leaf_page,
    pack_leaves, read_leaf,
};
use crate::{Error, Result, error::corrupt, object::patch::Patch, pager::Pager};
use std::{cmp::Ordering, collections::BTreeSet};

type Entry = (u32, Vec<u8>);
type Child = (u32, Entry);

fn compare(a: &Entry, b: &Entry) -> Ordering {
    a.1.cmp(&b.1).then(a.0.cmp(&b.0))
}

fn before(a: &Entry, b: &Entry, unique: bool) -> bool {
    if unique {
        a.1 < b.1
    } else {
        compare(a, b).is_lt()
    }
}

fn word(p: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(p[offset..offset + 2].try_into().unwrap())
}

fn number(p: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(p[offset..offset + 4].try_into().unwrap())
}

// Accept both compact native entries and the writer's full-width entries.
// The reader checks overlap and the lengths of reconstructed keys.
fn leaf(p: &[u8], width: usize, count: usize, pager: &mut Pager<'_>) -> Result<Vec<Entry>> {
    let rec = word(p, 22);
    let left = word(p, 24);
    let right = word(p, 26);
    let size = usize::from(word(p, 28));
    if !(1..=32).contains(&rec)
        || !(1..=16).contains(&left)
        || !(1..=16).contains(&right)
        || size != usize::from(rec + left + right).div_ceil(8)
        || u64::from(number(p, 14)) != (1u64 << rec) - 1
        || u64::from(word(p, 18)) != (1u64 << left) - 1
        || u64::from(word(p, 20)) != (1u64 << right) - 1
    {
        return Err(corrupt("unknown index leaf packing"));
    }
    let mut entries = Vec::new();
    read_leaf(
        p,
        width,
        count,
        &mut |n| pager.materialize_object(n as u64),
        |number, key| {
            entries.push((number, key.to_vec()));
            Ok(())
        },
    )?;
    let mut used = LEAF_HEADER + count * size;
    let mut significant = 0;
    for bytes in p[LEAF_HEADER..used].chunks_exact(size) {
        let mut raw = [0; 8];
        raw[..size].copy_from_slice(bytes);
        let bits = u64::from_le_bytes(raw);
        let shared = ((bits >> rec) & u64::from(word(p, 18))) as usize;
        let zeros = ((bits >> (rec + left)) & u64::from(word(p, 20))) as usize;
        if shared > significant {
            return Err(corrupt("index prefix extends beyond previous key"));
        }
        significant = width - zeros;
        used += significant - shared;
    }
    if used + usize::from(word(p, 12)) != p.len() {
        return Err(corrupt("invalid leaf free space"));
    }
    Ok(entries)
}

enum Node {
    Leaf(Vec<Entry>),
    Branch(Vec<Child>),
}

struct Editor {
    patch: Patch,
    ps: usize,
    claimed: BTreeSet<u32>,
    free: u32,
    end: u32,
    // Patch these links after all full-page replacements, since the next
    // sibling can itself split in this batch.
    backlinks: Vec<(u32, u32)>,
    leaf_depth: Option<usize>,
}

impl Editor {
    fn claim(&mut self, page: u32) -> Result<()> {
        if page == 0 || page as usize >= self.patch.object.pages.len() || !self.claimed.insert(page)
        {
            return Err(corrupt("invalid or shared index page"));
        }
        Ok(())
    }

    fn read(&self, pager: &mut Pager<'_>, page: u32) -> Result<Vec<u8>> {
        let physical = self
            .patch
            .object
            .pages
            .get(page as usize)
            .ok_or_else(|| corrupt("index page out of range"))?;
        pager.read_page(*physical)
    }

    fn allocate(&mut self, pager: &mut Pager<'_>) -> Result<u32> {
        if self.free != 0 {
            let page = self.free;
            self.claim(page)?;
            let data = self.read(pager, page)?;
            // Only the link is live. Store overwrites the entire stale page.
            self.free = number(&data, 0);
            if self.free as usize >= self.patch.object.pages.len()
                || self.claimed.contains(&self.free)
            {
                return Err(corrupt("invalid free index page link"));
            }
            return Ok(page);
        }
        let page = self.end;
        self.end = page
            .checked_add(1)
            .ok_or_else(|| corrupt("index page number overflow"))?;
        Ok(page)
    }

    fn children(&mut self, p: &[u8], width: usize, count: usize) -> Result<Vec<Child>> {
        let stride = width + 8;
        let end = BRANCH_HEADER + count * stride;
        if count == 0 || end > p.len() {
            return Err(corrupt("invalid index branch size"));
        }
        let mut children = Vec::with_capacity(count);
        for entry in p[BRANCH_HEADER..end].chunks_exact(stride) {
            let rec = u32::from_be_bytes(entry[width..width + 4].try_into().unwrap());
            let child = u32::from_be_bytes(entry[width + 4..].try_into().unwrap());
            self.claim(child)?;
            children.push((child, (rec, entry[..width].to_vec())));
        }
        Ok(children)
    }

    fn node(
        &mut self,
        pager: &mut Pager<'_>,
        tree: &Tree,
        page: u32,
        depth: usize,
        upper: Option<&Entry>,
    ) -> Result<(Node, u16, u32, u32)> {
        if depth > 16 {
            return Err(corrupt("index depth exceeds reader limit"));
        }
        let p = self.read(pager, page)?;
        let flags = word(&p, 0);
        let count = usize::from(word(&p, 2));
        let prev = number(&p, 4);
        let next = number(&p, 8);
        let root = depth == 0;
        if flags & !(FLAG_ROOT | FLAG_LEAF) != 0
            || (flags & FLAG_ROOT != 0) != root
            || [prev, next].into_iter().any(|link| {
                link != NONE
                    && (root
                        || link == 0
                        || link == page
                        || link as usize >= self.patch.object.pages.len())
            })
        {
            return Err(corrupt("invalid index flags or sibling links"));
        }
        let width = tree.key_len;
        let node = if flags & FLAG_LEAF != 0 {
            if self
                .leaf_depth
                .replace(depth)
                .is_some_and(|old| old != depth)
            {
                return Err(corrupt("unequal index leaf depths"));
            }
            let entries = leaf(&p, width, count, pager)?;
            if entries.iter().any(|e| e.0 == 0)
                || entries
                    .windows(2)
                    .any(|w| !before(&w[0], &w[1], tree.unique))
                || upper.is_some_and(|max| entries.last() != Some(max))
            {
                return Err(corrupt("invalid index leaf order or maximum"));
            }
            Node::Leaf(entries)
        } else {
            let old = self.children(&p, width, count)?;
            if old.iter().any(|(_, e)| e.0 == 0)
                || old
                    .windows(2)
                    .any(|w| !before(&w[0].1, &w[1].1, tree.unique))
                || upper.is_some_and(|max| &old[count - 1].1 != max)
            {
                return Err(corrupt("invalid index branch order or maximum"));
            }
            Node::Branch(old)
        };
        Ok((node, flags, prev, next))
    }

    // Follow the actual fences, including the last one. Unlike insertion,
    // a lookup beyond the rightmost maximum must fail. Each touched page
    // is decoded once for the whole sorted batch.
    fn verify_paths(
        &mut self,
        pager: &mut Pager<'_>,
        tree: &Tree,
        page: u32,
        depth: usize,
        upper: Option<&Entry>,
        mut wanted: &[Entry],
    ) -> Result<(u32, u32)> {
        let (node, flags, prev, next) = self.node(pager, tree, page, depth, upper)?;
        match node {
            Node::Leaf(entries) => {
                for (link, offset) in [(prev, 8), (next, 4)] {
                    if link != NONE {
                        let sibling = self.read(pager, link)?;
                        if link == self.free
                            || word(&sibling, 0) != flags
                            || number(&sibling, offset) != page
                        {
                            return Err(corrupt("invalid index leaf sibling backlink"));
                        }
                    }
                }
                for entry in wanted {
                    if entries.binary_search_by(|e| compare(e, entry)).is_err() {
                        return Err(corrupt("appended record missing from index leaf"));
                    }
                }
            }
            Node::Branch(children) => {
                for (i, (child, max)) in children.iter().enumerate() {
                    let n = wanted.partition_point(|entry| !before(max, entry, tree.unique));
                    if n != 0 {
                        let (left, right) = self.verify_paths(
                            pager,
                            tree,
                            *child,
                            depth + 1,
                            Some(max),
                            &wanted[..n],
                        )?;
                        // A missing link is valid only at the edge of the level.
                        if (left == NONE) != (i == 0 && prev == NONE)
                            || (right == NONE) != (i + 1 == children.len() && next == NONE)
                            || (i > 0 && left != children[i - 1].0)
                            || (i + 1 < children.len() && right != children[i + 1].0)
                        {
                            return Err(corrupt("index sibling links differ from branch order"));
                        }
                        wanted = &wanted[n..];
                    }
                }
                if !wanted.is_empty() {
                    return Err(corrupt("appended key exceeds index maximum"));
                }
            }
        }
        Ok((prev, next))
    }

    fn insert(
        &mut self,
        pager: &mut Pager<'_>,
        tree: &Tree,
        page: u32,
        depth: usize,
        upper: Option<&Entry>,
        incoming: &[Entry],
    ) -> Result<Vec<Child>> {
        let (node, flags, prev, next) = self.node(pager, tree, page, depth, upper)?;
        let root = depth == 0;
        let width = tree.key_len;
        let mut parts = match node {
            Node::Leaf(mut entries) => {
                entries.extend_from_slice(incoming);
                entries.sort_by(compare);
                if entries
                    .windows(2)
                    .any(|w| !before(&w[0], &w[1], tree.unique))
                {
                    return Err(Error::Refused("duplicate index key on append".into()));
                }
                pack_leaves(self.ps, width, &entries)
                    .into_iter()
                    .map(|group| {
                        let last = group.last().unwrap();
                        let bytes = leaf_page(self.ps, width, FLAG_LEAF, NONE, NONE, &group);
                        ((last.0, last.1.clone()), bytes)
                    })
                    .collect::<Vec<_>>()
            }
            Node::Branch(old) => {
                let count = old.len();
                let mut children = Vec::new();
                let mut rest = incoming;
                for (i, (child, max)) in old.iter().enumerate() {
                    // Equality on a unique key must go left even when the
                    // incoming physical record number exceeds the old one.
                    let n = if i + 1 == count {
                        rest.len()
                    } else {
                        rest.partition_point(|entry| !before(max, entry, tree.unique))
                    };
                    if n == 0 {
                        children.push((*child, max.clone()));
                    } else {
                        children.extend(self.insert(
                            pager,
                            tree,
                            *child,
                            depth + 1,
                            Some(max),
                            &rest[..n],
                        )?);
                        rest = &rest[n..];
                    }
                }
                if children == old {
                    return Ok(vec![(page, old[count - 1].1.clone())]);
                }
                branches(self.ps, width, &children)
            }
        };
        if parts.len() > 1 && next != NONE {
            let sibling = self.read(pager, next)?;
            if word(&sibling, 0) != flags || number(&sibling, 4) != page {
                return Err(corrupt("invalid index sibling backlink"));
            }
        }
        let result = self.store(pager, page, root, prev, next, &mut parts)?;
        if result.len() > 1 && next != NONE {
            self.backlinks.push((next, result.last().unwrap().0));
        }
        Ok(result)
    }

    fn store(
        &mut self,
        pager: &mut Pager<'_>,
        first: u32,
        root: bool,
        mut prev: u32,
        next: u32,
        parts: &mut [(Entry, Vec<u8>)],
    ) -> Result<Vec<Child>> {
        let mut result = Vec::new();
        let mut page = first;
        let count = parts.len();
        for (i, (max, bytes)) in parts.iter_mut().enumerate() {
            if bytes.len() != self.ps {
                return Err(corrupt("incomplete index page replacement"));
            }
            let following = if i + 1 == count {
                next
            } else {
                self.allocate(pager)?
            };
            if root && count == 1 {
                bytes[0] |= FLAG_ROOT as u8;
            }
            bytes[4..8].copy_from_slice(&prev.to_le_bytes());
            bytes[8..12].copy_from_slice(&following.to_le_bytes());
            self.patch
                .put(pager, u64::from(page) * self.ps as u64, bytes)?;
            result.push((page, max.clone()));
            prev = page;
            page = following;
        }
        Ok(result)
    }

    fn root(&mut self, pager: &mut Pager<'_>, descriptor: u32, tree: &mut Tree) -> Result<u32> {
        self.claim(descriptor)?;
        let desc = self.read(pager, descriptor)?;
        let root = number(&desc, 0);
        let width = tree.key_len;
        if word(&desc, 6) != 0x80
            || desc[8..].iter().any(|&byte| byte != 0)
            || usize::from(word(&desc, 4)) != width
            || width == 0
            || width > (self.ps - LEAF_HEADER) / 2 - ENTRY_BYTES as usize
            || tree.entries.iter().any(|(_, key)| key.len() != width)
        {
            return Err(corrupt("unsupported index descriptor or key width"));
        }
        self.claim(root)?;
        self.leaf_depth = None;
        tree.entries.sort_by(compare);
        Ok(root)
    }

    fn update(&mut self, pager: &mut Pager<'_>, descriptor: u32, mut tree: Tree) -> Result<()> {
        let root = self.root(pager, descriptor, &mut tree)?;
        let width = tree.key_len;
        let mut level = self.insert(pager, &tree, root, 0, None, &tree.entries)?;
        let mut depth = self.leaf_depth.unwrap();
        while level.len() > 1 {
            depth += 1;
            if depth > 16 {
                return Err(Error::Refused("append exceeds index depth limit".into()));
            }
            let first = self.allocate(pager)?;
            let mut parts = branches(self.ps, width, &level);
            level = self.store(pager, first, true, NONE, NONE, &mut parts)?;
        }
        let new_root = level[0].0;
        if root != new_root {
            self.patch.put(
                pager,
                u64::from(descriptor) * self.ps as u64,
                &new_root.to_le_bytes(),
            )?;
        }
        Ok(())
    }
}

fn branches(ps: usize, width: usize, children: &[Child]) -> Vec<(Entry, Vec<u8>)> {
    let capacity = ((ps - BRANCH_HEADER) / (width + 8) / 2 + 1).max(2);
    let groups = children.len().div_ceil(capacity);
    children
        .chunks(children.len().div_ceil(groups))
        .map(|group| {
            let mut page = vec![0; ps];
            page[2..4].copy_from_slice(&(group.len() as u16).to_le_bytes());
            for (bytes, (child, (record, key))) in
                page[BRANCH_HEADER..].chunks_exact_mut(width + 8).zip(group)
            {
                bytes[..width].copy_from_slice(key);
                bytes[width..width + 4].copy_from_slice(&record.to_be_bytes());
                bytes[width + 4..].copy_from_slice(&child.to_be_bytes());
            }
            (group.last().unwrap().1.clone(), page)
        })
        .collect()
}

fn open(pager: &mut Pager<'_>, header: u32, count: usize) -> Result<(Editor, Vec<u8>)> {
    let patch = Patch::open(pager, header)?;
    let ps = pager.page_size();
    if !patch.object.len.is_multiple_of(ps as u64) || count >= ps / 4 {
        return Err(corrupt("invalid index object length or descriptor count"));
    }
    let end = u32::try_from(patch.object.pages.len())
        .map_err(|_| corrupt("index page count overflow"))?;
    let mut editor = Editor {
        patch,
        ps,
        end,
        claimed: BTreeSet::new(),
        free: 0,
        backlinks: Vec::new(),
        leaf_depth: None,
    };
    let header = editor.read(pager, 0)?;
    if header[(count + 1) * 4..].iter().any(|&byte| byte != 0) {
        return Err(corrupt("unexpected index descriptor slots"));
    }
    editor.free = number(&header, 0);
    Ok((editor, header))
}

pub(crate) fn verify(
    pager: &mut Pager<'_>,
    header: u32,
    trees: Vec<Tree>,
    expected_free: u32,
) -> Result<()> {
    let (mut reader, descriptors) = open(pager, header, trees.len())?;
    if reader.free != expected_free {
        return Err(corrupt(format!(
            "object header {header}: index free head {}, expected {expected_free}",
            reader.free
        )));
    }
    if reader.free != 0 {
        reader.claim(reader.free)?;
    }
    for (i, mut tree) in trees.into_iter().enumerate() {
        let descriptor = number(&descriptors, (i + 1) * 4);
        let root = reader.root(pager, descriptor, &mut tree)?;
        reader.verify_paths(pager, &tree, root, 0, None, &tree.entries)?;
    }
    Ok(())
}

pub(crate) fn plan(pager: &mut Pager<'_>, header: u32, trees: Vec<Tree>) -> Result<(Patch, u32)> {
    let (mut editor, header) = open(pager, header, trees.len())?;
    let end = editor.end;
    let ps = editor.ps;
    for (i, tree) in trees.into_iter().enumerate() {
        let descriptor = number(&header, (i + 1) * 4);
        editor.update(pager, descriptor, tree)?;
    }
    if editor.free >= end || editor.claimed.contains(&editor.free) {
        return Err(corrupt("invalid index free list head"));
    }
    if editor.free != number(&header, 0) {
        // A cycle beyond the consumed prefix could make a freshly
        // allocated page reachable again as free.
        let mut remaining = editor.free;
        while remaining != 0 {
            editor.claim(remaining)?;
            remaining = number(&editor.read(pager, remaining)?, 0);
        }
        editor.patch.put(pager, 0, &editor.free.to_le_bytes())?;
    }
    for (page, prev) in editor.backlinks {
        editor
            .patch
            .put(pager, u64::from(page) * ps as u64 + 4, &prev.to_le_bytes())?;
    }
    Ok((editor.patch, editor.free))
}
