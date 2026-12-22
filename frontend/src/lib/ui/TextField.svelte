<script lang="ts">
	import type { HTMLInputAttributes } from 'svelte/elements';

	interface Props extends Omit<HTMLInputAttributes, 'value' | 'id'> {
		/** Visible label; every input has one. */
		label: string;
		value?: string;
		/** Shown below the input and announced; marks the input invalid. */
		error?: string;
		/** Help text below the input. */
		hint?: string;
	}

	let { label, value = $bindable(''), error, hint, type = 'text', ...rest }: Props = $props();

	const id = $props.id();
	const describedBy = $derived(
		[error ? `${id}-error` : null, hint ? `${id}-hint` : null].filter(Boolean).join(' ') ||
			undefined
	);
</script>

<!-- Label above the input: long labels and long values both fit on a narrow phone. -->
<div class="field">
	<label for={id}>{label}</label>
	<input
		{id}
		{type}
		aria-invalid={error ? 'true' : undefined}
		aria-describedby={describedBy}
		bind:value
		{...rest}
	/>
	{#if error}<p id="{id}-error" class="error">{error}</p>{/if}
	{#if hint}<p id="{id}-hint" class="hint">{hint}</p>{/if}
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
	input {
		width: 100%;
		min-height: var(--tap);
		padding: 0 var(--space-3);
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font-size: var(--input-size);
	}
	/* iOS centres a date and gives the empty field no height of its own. */
	input:is([type='date'], [type='datetime-local']) {
		appearance: none;
		min-width: 0;
		text-align: start;
	}
	input:is([type='date'], [type='datetime-local'])::-webkit-date-and-time-value {
		margin: 0;
		text-align: start;
	}
	input:focus-visible {
		border-color: var(--focus);
		outline-width: 2px;
		outline-offset: 0;
	}
	input[aria-invalid='true'] {
		border-color: var(--danger);
		color: var(--danger);
	}
	p {
		margin: 0;
		font-size: var(--text-footnote);
	}
	.error {
		color: var(--danger);
	}
	.hint {
		color: var(--text-secondary);
	}
</style>
