<script lang="ts">
	import Icon from './Icon.svelte';

	interface Props {
		/** Visible label. */
		label: string;
		options: { value: string; label: string }[];
		value?: string;
		error?: string;
		hint?: string;
		name?: string;
	}

	let { label, options, value = $bindable(''), error, hint, name }: Props = $props();

	const id = $props.id();
	const describedBy = $derived(
		[error ? `${id}-error` : null, hint ? `${id}-hint` : null].filter(Boolean).join(' ') ||
			undefined
	);
</script>

<!-- The native picker, for choices that are made rarely; looks like a text field. -->
<div class="field">
	<label for={id}>{label}</label>
	<div class="box">
		<select
			{id}
			{name}
			aria-invalid={error ? 'true' : undefined}
			aria-describedby={describedBy}
			bind:value
		>
			{#each options as option (option.value)}
				<option value={option.value}>{option.label}</option>
			{/each}
		</select>
		<span class="chevron"><Icon name="down" size={18} weight={2.4} /></span>
	</div>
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
	.box {
		position: relative;
		display: flex;
	}
	select {
		appearance: none;
		flex: 1;
		width: 100%;
		min-width: 0;
		min-height: var(--tap);
		margin: 0;
		padding: 0 2.75rem 0 var(--space-3);
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font: inherit;
		font-size: var(--input-size);
		text-overflow: ellipsis;
	}
	select:focus-visible {
		border-color: var(--focus);
		outline-width: 2px;
		outline-offset: 0;
	}
	select[aria-invalid='true'] {
		border-color: var(--danger);
	}
	.chevron {
		position: absolute;
		inset-block: 0;
		inset-inline-end: var(--space-3);
		display: flex;
		align-items: center;
		color: var(--accent-text);
		pointer-events: none;
	}
	p {
		font-size: var(--text-footnote);
	}
	.error {
		color: var(--danger);
	}
	.hint {
		color: var(--text-secondary);
	}
</style>
