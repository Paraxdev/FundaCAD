<script setup lang="ts">
// The label comes from untrusted STEP names, so it is interpolated, never markup, and esc() would double-escape.
// Rename, menu and drop are opt-in by prop, without them the head is a read-only heading.

import { computed, inject, nextTick, ref, useId, useTemplateRef, watch } from "vue";
import Icon from "./Icon.vue";
import IconButton from "../ui/IconButton.vue";
import TreeItem from "../ui/TreeItem.vue";
import { TREE, type TreeItemActions } from "../ui/treeContext";
import { t } from "../../i18n";
import { eyeHelp, eyeName, keyClick, stateWords, useKeyRename } from "./treeRowKeys";
import { fmtKeys } from "../../input/platform";
import InlineLabel from "./InlineLabel.vue";
import { folderIndent } from "../../ui/browserTree";
import { contextMenu, type CtxItem } from "../../ui/menu";
import { useBrowserStore } from "../../stores/browser";

const props = defineProps<{
  label: string;
  /** An icon NAME from ui/icons.ts, not a character, see featureMeta.ts. */
  icon: string;
  count: number;
  depth: number;
  collapsed: boolean;
  /** Eye state. Omit both `toggleVis` and `eyeDown` to render no eye at all. */
  visible?: boolean | undefined;
  toggleVis?: (() => void) | undefined;
  /** A press on the eye, which replaces the click toggle when given; see TreeRow. */
  eyeDown?: ((e: PointerEvent) => void) | undefined;
  /** The pointer entered this head, which is how a paint drag reaches it. */
  eyeOver?: (() => void) | undefined;
  /** Stable id (an element's), so a head can be renamed programmatically the
   *  way a row can, through the store's pendingRenameId. */
  id?: string | undefined;
  /** Omit to leave the head read-only. */
  rename?: ((name: string) => void) | undefined;
  /** Built only when a pointer or keyboard opens the menu, using current state. */
  extraMenu?: (() => CtxItem[]) | undefined;
  /** "Delete" row on the right-click menu. */
  remove?: (() => void) | undefined;
  /** Begin dragging whatever this head stands for. */
  dragStart?: (() => void) | undefined;
  /** Asked on every dragover, so it reads the drag off the store: dataTransfer is unreadable until the drop. */
  acceptDrop?: (() => boolean) | undefined;
  dropHere?: (() => void) | undefined;
  /** Given, a click on the head selects what the folder holds and only the caret
   *  (or a double-click) opens and closes it. */
  activate?: ((e: MouseEvent) => void) | undefined;
  selected?: boolean | undefined;
  /** The head's key in the Tree it sits in, the id or label when left out. */
  treeKey?: string | undefined;
}>();

const emit = defineEmits<{ toggle: [] }>();

const browser = useBrowserStore();
const labelEl = useTemplateRef<InstanceType<typeof InlineLabel>>("labelEl");
const item = useTemplateRef<InstanceType<typeof TreeItem>>("item");
const stateId = useId();
const helpId = useId();
const inTree = inject(TREE, null) !== null;
const hasEye = computed(() => !!(props.toggleVis || props.eyeDown));
const state = computed(() =>
  stateWords([
    props.count > 0 && t("items.state.count", { n: props.count }),
    hasEye.value && props.visible === false && t("items.state.hidden"),
  ]),
);

const caretTip = computed(() =>
  t("items.folder.caret", { collapsed: props.collapsed ? "yes" : "no", label: props.label }),
);

// Only nested heads carry an inline padding, so a top-level folder keeps
// whatever the stylesheet gives it.
const style = computed(() => (props.depth > 0 ? { paddingLeft: `${folderIndent(props.depth)}px` } : undefined));

function onClick(e: MouseEvent) {
  if (props.activate && !(e.target as HTMLElement | null)?.closest?.(".tree-caret")) props.activate(e);
  else emit("toggle");
}

// A caret left focused by a mouse click would fold the folder again on a later Enter or Space.
function onCaretClick(e: MouseEvent) {
  if (e.detail > 0) (e.currentTarget as HTMLElement | null)?.blur();
}

function onDblClick(e: MouseEvent) {
  if (!props.activate || (e.target as HTMLElement | null)?.closest?.(".tree-caret, .tree-label.renaming")) return;
  emit("toggle");
}

/** Same reason as TreeRow: Shift-click takes a run, not a text selection. */
function onMouseDown(e: MouseEvent) {
  if (e.shiftKey && !(e.target as HTMLElement | null)?.closest?.(".tree-label.renaming")) e.preventDefault();
}

function startRename() {
  void nextTick(() => labelEl.value?.start());
}
const keyRename = useKeyRename(startRename, () => item.value?.$el as HTMLElement | undefined);

// A freshly made element starts its own rename, so naming it is typing. Same field and immediate watch as TreeRow.
watch(
  () => browser.pendingRenameId,
  (id) => {
    if (!id || id !== props.id) return;
    browser.pendingRenameId = null;
    keyRename.start();
  },
  { immediate: true },
);

function menuItems(): CtxItem[] {
  const items: CtxItem[] = [...(props.extraMenu?.() ?? [])];
  if (props.toggleVis)
    items.push({
      label: props.visible === false ? t("items.row.show") : t("items.row.hide"),
      onClick: props.toggleVis,
    });
  if (props.rename) items.push({ label: t("items.row.rename"), onClick: () => keyRename.start() });
  if (props.remove) items.push({ label: t("items.row.delete"), danger: true, onClick: props.remove });
  return items;
}
function openMenu(e: MouseEvent) {
  const items = menuItems();
  if (!items.length) return;
  e.preventDefault();
  e.stopPropagation();
  contextMenu(e.clientX, e.clientY, items);
}

// Enter opens and closes the head, as a double click does; Space selects what it holds when it selects.
const keys = computed<TreeItemActions>(() => {
  const { activate, rename, remove } = props;
  return {
    select: activate && ((e) => activate(keyClick(e))),
    open: () => emit("toggle"),
    toggle: (open) => {
      if (open === props.collapsed) emit("toggle");
    },
    rename: rename && (() => keyRename.start()),
    remove: remove && (() => remove()),
    menu: (r) => {
      const items = menuItems();
      if (items.length) contextMenu(r.left + 24, r.bottom, items);
    },
  };
});

// The eye, handled as in TreeRow.
function onEyeDown(e: PointerEvent) {
  if (!props.eyeDown || e.button !== 0) return;
  e.preventDefault();
  const el = e.currentTarget as Element | null;
  if (el?.hasPointerCapture?.(e.pointerId)) el.releasePointerCapture(e.pointerId);
  props.eyeDown(e);
}
/** A pointer click was handled by its press. A click with no pointer (detail 0: keyboard, assistive tech, click())
 *  still toggles, or the eye works for a mouse only. */
function onEyeClick(e: MouseEvent) {
  if (props.eyeDown && e.detail > 0) return;
  props.toggleVis?.();
}
function onDragStart(e: DragEvent) {
  if (browser.painting) {
    e.preventDefault();
    return;
  }
  props.dragStart?.();
}

// A counter, not a flag: dragenter and dragleave also fire across the head's child spans, and a flag would flicker.
const inside = ref(0);
const canTake = computed(() => !!props.dropHere && props.acceptDrop?.() !== false);

function onOver(e: DragEvent) {
  if (!canTake.value) return;
  e.preventDefault(); // the only way to say "a drop is allowed here"
  e.stopPropagation();
  if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
}
function onEnter() {
  if (canTake.value) inside.value++;
}
function onLeave() {
  if (inside.value > 0) inside.value--;
}
function onDrop(e: DragEvent) {
  inside.value = 0;
  if (!canTake.value) return;
  e.preventDefault();
  e.stopPropagation();
  props.dropHere?.();
}
</script>

<template>
  <TreeItem
    ref="item"
    class="tree-folder"
    :item-key="treeKey ?? id ?? label"
    :label="label"
    :selected="!!selected"
    :selectable="!!activate"
    :describedby="state ? stateId : undefined"
    :actions="keys"
    :data-id="id"
    :class="{ 'drop-into': inside > 0, selected: selected }"
    :style="style"
    :draggable="!!dragStart"
    @mousedown="onMouseDown"
    @click="onClick"
    @dblclick="onDblClick"
    @contextmenu="openMenu"
    @dragstart="onDragStart"
    @dragend="browser.endDrag()"
    @dragenter="onEnter"
    @dragleave="onLeave"
    @dragover="onOver"
    @drop="onDrop"
    @pointerenter="eyeOver?.()"
    @keydown.capture="keyRename.onKeydownCapture"
  >
    <IconButton
      class="tree-caret"
      variant="plain"
      size="sm"
      :icon="collapsed ? 'caretRight' : 'caretDown'"
      :icon-size="11"
      :tip="caretTip"
      :aria-expanded="!collapsed"
      :tabindex="inTree ? -1 : undefined"
      @click="onCaretClick"
    />
    <span class="feature-icon"><Icon :name="icon" :size="14" /></span>
    <InlineLabel ref="labelEl" :text="label" :rename="rename" />
    <span style="flex: 1"></span>
    <span class="tree-count">{{ count || "" }}</span>
    <span v-if="state" :id="stateId" class="sr-only tree-state">{{ state }}</span>
    <!-- .stop: the eye sits inside the head, and a bare click would also
         collapse the section it is trying to hide. -->
    <IconButton
      v-if="toggleVis || eyeDown"
      class="tree-eye"
      variant="plain"
      size="sm"
      :icon="visible === false ? 'hidden' : 'visible'"
      :icon-size="13"
      :tip="fmtKeys(eyeHelp())"
      :aria-label="eyeName(visible, label)"
      :aria-describedby="helpId"
      :tabindex="inTree ? -1 : undefined"
      :data-visible="visible !== false"
      @pointerdown.stop="onEyeDown"
      @click.stop="onEyeClick"
    />
    <span v-if="hasEye" :id="helpId" class="sr-only">{{ fmtKeys(eyeHelp()) }}</span>
  </TreeItem>
</template>
