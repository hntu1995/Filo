import type { ConditionNode } from '../types';

export type DropPosition = 'before' | 'after' | 'inside';

export function reorderList<T>(
  items: T[],
  fromIdx: number,
  toIdx: number,
  position: 'before' | 'after' = 'before'
): T[] {
  if (
    fromIdx < 0 ||
    fromIdx >= items.length ||
    toIdx < 0 ||
    toIdx >= items.length ||
    fromIdx === toIdx
  ) {
    return items;
  }
  const copy = [...items];
  const [moved] = copy.splice(fromIdx, 1);
  let targetIdx = position === 'after' ? toIdx + 1 : toIdx;
  if (fromIdx < targetIdx) {
    targetIdx -= 1;
  }
  targetIdx = Math.max(0, Math.min(copy.length, targetIdx));
  copy.splice(targetIdx, 0, moved);
  return copy;
}

function containsNodeId(node: ConditionNode, targetId: string): boolean {
  if (node.id === targetId) return true;
  if (node.nodeType === 'group') {
    return node.children.some((c) => containsNodeId(c, targetId));
  }
  return false;
}

function extractNodeById(
  nodes: ConditionNode[],
  sourceId: string
): { extracted: ConditionNode | null; rest: ConditionNode[] } {
  let extracted: ConditionNode | null = null;
  const rest: ConditionNode[] = [];

  for (const node of nodes) {
    if (node.id === sourceId) {
      extracted = node;
      continue;
    }
    if (node.nodeType === 'group' && !extracted) {
      const sub = extractNodeById(node.children, sourceId);
      if (sub.extracted) {
        extracted = sub.extracted;
        rest.push({ ...node, children: sub.rest });
        continue;
      }
    }
    rest.push(node);
  }

  return { extracted, rest };
}

function insertNodeRelative(
  nodes: ConditionNode[],
  nodeToInsert: ConditionNode,
  targetId: string,
  position: DropPosition
): { inserted: boolean; next: ConditionNode[] } {
  const out: ConditionNode[] = [];
  let inserted = false;

  for (const node of nodes) {
    if (node.id === targetId) {
      if (position === 'inside' && node.nodeType === 'group') {
        out.push({ ...node, children: [...node.children, nodeToInsert] });
        inserted = true;
      } else if (position === 'before') {
        out.push(nodeToInsert, node);
        inserted = true;
      } else {
        out.push(node, nodeToInsert);
        inserted = true;
      }
      continue;
    }

    if (node.nodeType === 'group' && !inserted) {
      const sub = insertNodeRelative(node.children, nodeToInsert, targetId, position);
      if (sub.inserted) {
        inserted = true;
        out.push({ ...node, children: sub.next });
        continue;
      }
    }

    out.push(node);
  }

  return { inserted, next: out };
}

export function moveConditionNode(
  nodes: ConditionNode[],
  sourceId: string,
  targetId: string,
  position: DropPosition
): ConditionNode[] {
  if (!sourceId || !targetId || sourceId === targetId) {
    return nodes;
  }

  // Prevent moving a group inside itself or one of its descendants
  const { extracted, rest } = extractNodeById(nodes, sourceId);
  if (!extracted) {
    return nodes;
  }
  if (containsNodeId(extracted, targetId)) {
    return nodes;
  }

  if (targetId === '__ROOT__') {
    return [...rest, extracted];
  }

  const { inserted, next } = insertNodeRelative(rest, extracted, targetId, position);
  return inserted ? next : nodes;
}
