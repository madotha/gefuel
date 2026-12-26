<script lang="ts">
	import { fitsDecimals } from '#lib/number.ts';

	interface Props {
		/** Visible label; every input has one. */
		label: string;
		/** The text as typed; src/lib/number.ts turns it into a decimal string. */
		value?: string;
		/** `decimal` for litres and prices, `numeric` for whole numbers such as the odometer. */
		mode?: 'decimal' | 'numeric';
		unit?: string;
		/** Below the input, left: e.g. the last odometer reading. */
		hint?: string;
		/** Below the input, right, in the accent colour: what follows from the typed value. */
		note?: string;
		/** Shown below the input and announced; marks the input invalid. */
		error?: string;
		name?: string;
		enterkeyhint?: 'next' | 'done' | 'go' | 'send';
		/** Decimals that can be typed; more are refused at the key. */
		decimals?: number;
		/** Thousands are likely ("1.200,50"): three digits after a separator can be typed, and saving checks what they mean. */
		grouped?: boolean;
	}

	let {
		label,
		value = $bindable(''),
		mode = 'decimal',
		unit,
		hint,
		note,
		error,
		name,
		enterkeyhint = 'next',
		decimals,
		grouped = false
	}: Props = $props();

	const id = $props.id();
	const describedBy = $derived(
		[error && `${id}-error`, (hint || note) && `${id}-below`].filter(Boolean).join(' ') || undefined
	);

	/** Only digits and separators, and no decimal too many. A pasted text goes through and is checked on saving. */
	function filter(event: InputEvent & { currentTarget: HTMLInputElement }) {
		const { data, inputType, currentTarget: input } = event;
		if (inputType !== 'insertText' || data === null) return;
		const start = input.selectionStart ?? input.value.length;
		const end = input.selectionEnd ?? start;
		const next = input.value.slice(0, start) + data + input.value.slice(end);
		if (
			/[^\d.,'’\s]/.test(data) ||
			(decimals !== undefined && !fitsDecimals(next, decimals, grouped))
		) {
			event.preventDefault();
		}
	}
</script>

<!-- One row of a grouped card (inside Cell): label, a large number, the unit. -->
<!-- Never type="number": it rejects the decimal comma in some browsers and languages. -->
<div class="field">
	<div class="row">
		<label for={id}>{label}</label>
		<span class="value">
			<input
				class="number"
				{id}
				{name}
				type="text"
				inputmode={mode}
				{enterkeyhint}
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				aria-invalid={error ? 'true' : undefined}
				aria-describedby={describedBy}
				onbeforeinput={filter}
				bind:value
			/>
			{#if unit}<span class="unit">{unit}</span>{/if}
		</span>
	</div>
	{#if error}<p id="{id}-error" class="error">{error}</p>{/if}
	{#if hint || note}
		<p id="{id}-below" class="below">
			<span>{hint}</span>
			<span class="note" role="status">{note}</span>
		</p>
	{/if}
</div>

<style>
	.field {
		flex: 1;
		min-width: 0;
	}
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0 var(--space-3);
	}
	label {
		display: flex;
		align-items: center;
		min-width: 0;
		min-height: var(--tap);
		overflow-wrap: anywhere;
	}
	.value {
		display: flex;
		align-items: baseline;
		justify-content: flex-end;
		flex: 1 1 8rem;
		gap: 0.375rem;
		min-width: 0;
	}
	input {
		flex: 1;
		min-width: 0;
		width: 100%;
		min-height: var(--tap);
		padding: 0 var(--space-1);
		border: 0;
		border-radius: var(--radius-field);
		background: transparent;
		color: var(--text);
		text-align: end;
		font-size: var(--number-field);
	}
	/* Inside: it covers neither the unit nor the text below. */
	input:focus-visible {
		outline-width: 2px;
		outline-offset: -2px;
	}
	input[aria-invalid='true'] {
		color: var(--danger);
	}
	.unit {
		min-width: 2.125rem;
		font-size: var(--text-callout);
		color: var(--text-secondary);
	}
	p {
		font-size: var(--text-footnote);
	}
	.error {
		color: var(--danger);
	}
	.below {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0 var(--space-3);
		color: var(--text-secondary);
	}
	.note {
		color: var(--accent-text);
		font-weight: 600;
	}
</style>
