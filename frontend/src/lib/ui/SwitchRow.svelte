<script lang="ts">
	interface Props {
		label: string;
		/** Small text below the label. */
		hint?: string;
		checked?: boolean;
		name?: string;
		disabled?: boolean;
	}

	let { label, hint, checked = $bindable(false), name, disabled = false }: Props = $props();

	const id = $props.id();
</script>

<!-- A native checkbox with the switch role; the whole row (inside Cell) toggles it. -->
<label>
	<span class="text">
		<span id="{id}-label">{label}</span>
		{#if hint}<span id="{id}-hint" class="hint">{hint}</span>{/if}
	</span>
	<input
		type="checkbox"
		role="switch"
		{name}
		{disabled}
		aria-labelledby="{id}-label"
		aria-describedby={hint ? `${id}-hint` : undefined}
		bind:checked
	/>
</label>

<style>
	label {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex: 1;
		gap: var(--space-3);
		min-height: var(--tap);
		cursor: pointer;
	}
	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.hint {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	input {
		appearance: none;
		position: relative;
		flex: none;
		width: 51px;
		height: 31px;
		margin: 0;
		border-radius: var(--radius-pill);
		background: var(--switch-off);
		cursor: pointer;
		transition: background 0.2s;
	}
	input::before {
		content: '';
		position: absolute;
		top: 2px;
		left: 2px;
		width: 27px;
		height: 27px;
		border-radius: 50%;
		background: #ffffff;
		box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
		transition: transform var(--motion-touch-time) var(--motion-touch-curve);
	}
	input:checked {
		background: var(--accent);
	}
	input:checked::before {
		transform: translateX(20px);
	}
	/* The thumb gives under the finger, like a drop. */
	input:active:not(:disabled)::before {
		transform: scale(var(--motion-press-round));
		transition-duration: var(--motion-press-time);
	}
	input:checked:active:not(:disabled)::before {
		transform: translateX(20px) scale(var(--motion-press-round));
	}
	@media (prefers-reduced-motion: reduce) {
		input:active:not(:disabled)::before {
			transform: none;
		}
		input:checked:active:not(:disabled)::before {
			transform: translateX(20px);
		}
	}
	input:disabled {
		opacity: 0.45;
	}
	/* High contrast mode drops the backgrounds: keep track and thumb visible. */
	@media (forced-colors: active) {
		input {
			border: 1px solid CanvasText;
		}
		input::before {
			background: CanvasText;
		}
	}
</style>
