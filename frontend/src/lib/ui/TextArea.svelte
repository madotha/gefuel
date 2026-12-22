<script lang="ts">
	import type { HTMLTextareaAttributes } from 'svelte/elements';

	interface Props extends Omit<HTMLTextareaAttributes, 'value' | 'id'> {
		/** Visible label. */
		label: string;
		value?: string;
		/** Shown below and announced; marks the field invalid. */
		error?: string;
	}

	let { label, value = $bindable(''), error, rows = 3, ...rest }: Props = $props();

	const id = $props.id();
</script>

<!-- A text field for several lines. -->
<div class="field">
	<label for={id}>{label}</label>
	<textarea
		{id}
		{rows}
		aria-invalid={error ? 'true' : undefined}
		aria-describedby={error ? `${id}-error` : undefined}
		bind:value
		{...rest}></textarea>
	{#if error}<p id="{id}-error">{error}</p>{/if}
</div>

<style>
	.field {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		flex: 1;
		min-width: 0;
		padding-block: var(--space-1);
	}
	label {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	textarea {
		width: 100%;
		min-height: var(--tap);
		padding: var(--space-2) var(--space-3);
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font: inherit;
		font-size: var(--input-size);
		resize: vertical;
	}
	textarea:focus-visible {
		border-color: var(--focus);
		outline-width: 2px;
		outline-offset: 0;
	}
	textarea[aria-invalid='true'] {
		border-color: var(--danger);
	}
	p {
		font-size: var(--text-footnote);
		color: var(--danger);
	}
</style>
