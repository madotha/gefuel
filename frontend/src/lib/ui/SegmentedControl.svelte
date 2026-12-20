<script lang="ts">
	interface Option {
		value: string;
		label: string;
		/** Language of the label, e.g. for language names. */
		lang?: string;
	}

	interface Props {
		/** Accessible name of the group. */
		label: string;
		options: Option[];
		value?: string;
		name?: string;
	}

	let { label, options, value = $bindable(''), name }: Props = $props();

	const id = $props.id();
</script>

<!-- Native radio buttons: keyboard and screen readers work without extra code. -->
<fieldset>
	<legend>{label}</legend>
	<div class="segments">
		{#each options as option (option.value)}
			<label lang={option.lang}>
				<input type="radio" name={name ?? id} value={option.value} bind:group={value} />
				<span>{option.label}</span>
			</label>
		{/each}
	</div>
</fieldset>

<style>
	fieldset {
		flex: 1;
		margin: 0;
		padding: var(--space-1) 0;
		border: 0;
		min-width: 0;
	}
	legend {
		padding: 0;
		margin-bottom: var(--space-2);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.segments {
		display: flex;
		gap: 2px;
		padding: 2px;
		border-radius: var(--radius);
		background: var(--surface-pressed);
	}
	label {
		position: relative;
		flex: 1;
		display: flex;
		align-items: center;
		justify-content: center;
		min-height: var(--tap);
		border-radius: calc(var(--radius) - 2px);
		cursor: pointer;
	}
	input {
		position: absolute;
		inset: 0;
		opacity: 0;
		margin: 0;
		cursor: pointer;
	}
	label:has(input:checked) {
		background: var(--surface);
		font-weight: 600;
		box-shadow: 0 1px 3px rgb(0 0 0 / 0.15);
	}
	label:has(input:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
</style>
