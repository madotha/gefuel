<script lang="ts">
	/**
	 * An edge that can be moved to the side: with the pointer, or with the arrow keys once it has the focus. A double click or Home
	 * gives back the standard. It stands in a positioned parent, whose styles say where.
	 */
	interface Props {
		label: string;
		/** The width it changes, in px at normal text size, and its limits. */
		value: number;
		min: number;
		max: number;
		/** The width grows to the left. */
		reverse?: boolean;
		/** Px per arrow key; with Shift four times as much. */
		step?: number;
		/** While it moves; `done`: let go, or a key. */
		onchange: (value: number, done: boolean) => void;
		onreset: () => void;
		/** The Enter key. */
		onenter?: () => void;
	}

	let {
		label,
		value,
		min,
		max,
		reverse = false,
		step = 8,
		onchange,
		onreset,
		onenter
	}: Props = $props();

	/** Where the pointer took hold, and the width then. */
	let held = $state.raw<{ x: number; value: number; scale: number } | null>(null);
	let went = false;
	const within = (px: number) => Math.round(Math.min(max, Math.max(min, px)));

	function down(event: PointerEvent & { currentTarget: HTMLElement }) {
		if (event.button !== 0) return;
		event.currentTarget.setPointerCapture(event.pointerId);
		// Larger text makes everything wider.
		const scale = parseFloat(getComputedStyle(document.documentElement).fontSize) / 16;
		went = false;
		held = { x: event.clientX, value, scale };
	}
	/** Else a quick second press selects text, and Safari drags that instead. */
	function grab(event: MouseEvent & { currentTarget: HTMLElement }) {
		event.preventDefault();
		event.currentTarget.focus({ focusVisible: false, preventScroll: true });
	}
	function moved(event: PointerEvent) {
		if (!held) return;
		const by = (event.clientX - held.x) / held.scale;
		const next = within(held.value + (reverse ? -by : by));
		if (next === value) return;
		went = true;
		onchange(next, false);
	}
	function up() {
		if (!held) return;
		held = null;
		if (went) onchange(value, true);
	}
	function key(event: KeyboardEvent) {
		if (event.metaKey || event.ctrlKey || event.altKey) return;
		const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
		if (by !== undefined) {
			const next = within(value + by * (reverse ? -1 : 1) * step * (event.shiftKey ? 4 : 1));
			if (next !== value) onchange(next, true);
		} else if (event.key === 'Home') onreset();
		else if (event.key === 'Enter' && onenter) onenter();
		else return;
		event.preventDefault();
		event.stopPropagation();
	}
</script>

<!-- A separator with the focus is a control: https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/ -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
	class={['divider', { held: held !== null }]}
	role="separator"
	aria-orientation="vertical"
	aria-label={label}
	aria-valuenow={Math.round(value)}
	aria-valuemin={Math.round(min)}
	aria-valuemax={Math.round(max)}
	tabindex="0"
	onpointerdown={down}
	onpointermove={moved}
	onpointerup={up}
	onpointercancel={up}
	onlostpointercapture={up}
	onmousedown={grab}
	ondragstart={(event) => event.preventDefault()}
	ondblclick={onreset}
	onkeydown={key}
></div>

<style>
	.divider {
		position: absolute;
		inset-block: 0;
		width: 24px;
		cursor: col-resize;
		touch-action: none;
		-webkit-user-select: none;
		user-select: none;
	}
	.divider::before {
		content: '';
		position: absolute;
		inset-block: var(--divider-inset, 0);
		inset-inline-start: var(--divider-at, 11px);
		width: 2px;
		border-radius: 1px;
		background: var(--divider-line, transparent);
	}
	.divider:is(:hover, .held, :focus-visible)::before {
		background: var(--accent);
	}
	.divider:focus-visible {
		outline-offset: -4px;
	}
	@media (forced-colors: active) {
		.divider::before {
			background: CanvasText;
		}
	}
</style>
