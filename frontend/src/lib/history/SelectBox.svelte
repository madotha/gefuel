<script lang="ts">
	import { tick } from 'svelte';

	/** A checkbox that fills its cell in the table, or its row in the list: all of it is the target, the box is drawn. */
	interface Props {
		label: string;
		checked: boolean;
		/** Only some of what it stands for are ticked: a dash. */
		some?: boolean;
		disabled?: boolean;
		/** Why it cannot be ticked. */
		reason?: string;
		/** Left out of the Tab order: the row has the key for it. */
		inRow?: boolean;
		/** In the list of the phone: the nearest positioned element, the row, is the target. */
		row?: boolean;
		/** `range`: with the Shift key. */
		onselect: (range: boolean) => void;
	}

	let {
		label,
		checked,
		some = false,
		disabled = false,
		reason,
		inRow = false,
		row = false,
		onselect
	}: Props = $props();
</script>

<span class={['cell', { row }]} title={disabled ? reason : undefined}>
	<input
		type="checkbox"
		aria-label={label}
		tabindex={inRow ? -1 : undefined}
		{checked}
		{disabled}
		{@attach (box: HTMLInputElement) => {
			box.indeterminate = some;
		}}
		onmousedown={(event) => {
			// Shift and a click would mark the text up to here.
			if (event.shiftKey) event.preventDefault();
		}}
		onclick={async (event) => {
			const box = event.currentTarget;
			onselect(event.shiftKey);
			// The click has changed it by itself; what counts is the selection.
			await tick();
			box.checked = checked;
			box.indeterminate = some;
		}}
	/>
	<svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
		{#if some}<path d="M5.5 10h9" />{:else if checked}<path d="m5 10.5 3.5 3.5L15 6.5" />{/if}
	</svg>
</span>

<style>
	.cell {
		position: relative;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 100%;
		min-width: var(--tap);
		height: 100%;
		min-height: var(--tap);
	}
	.row {
		position: static;
	}
	input {
		position: absolute;
		z-index: 1;
		inset: 0;
		width: 100%;
		height: 100%;
		margin: 0;
		appearance: none;
		border-radius: var(--radius-control);
		cursor: pointer;
	}
	.row input {
		border-radius: var(--radius);
		-webkit-tap-highlight-color: transparent;
	}
	.row svg {
		border-radius: 50%;
	}
	input:disabled {
		cursor: not-allowed;
	}
	input:focus-visible {
		outline-offset: -3px;
	}
	svg {
		position: relative;
		border: 2px solid var(--outline);
		border-radius: 0.375rem;
		background: var(--surface);
		fill: none;
		stroke: var(--on-accent);
		stroke-width: 2.4;
		stroke-linecap: round;
		stroke-linejoin: round;
		pointer-events: none;
		transition: transform var(--motion-touch-time) var(--motion-touch-curve);
	}
	input:active:not(:disabled) + svg {
		transform: scale(var(--motion-press-round));
		transition-duration: var(--motion-press-time);
	}
	@media (prefers-reduced-motion: reduce) {
		input:active:not(:disabled) + svg {
			transform: none;
		}
	}
	input:is(:checked, :indeterminate) + svg {
		border-color: var(--accent);
		background: var(--accent);
	}
	input:disabled + svg {
		opacity: 0.5;
	}
	@media (forced-colors: active) {
		svg {
			border-color: CanvasText;
			stroke: CanvasText;
		}
	}
</style>
