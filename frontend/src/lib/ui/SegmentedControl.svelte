<script lang="ts">
	import { follow } from '#lib/motion/index.ts';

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
		/** Shown below the options and announced with the group. */
		error?: string;
		/** The name is for screen readers only: what is around the control says it already. */
		quiet?: boolean;
	}

	let { label, options, value = $bindable(''), name, error, quiet = false }: Props = $props();

	const id = $props.id();

	let marker: HTMLElement;
	let glideTo: ReturnType<typeof follow>;
	$effect(() => {
		void value;
		glideTo ??= follow(marker);
		glideTo(marker.parentElement?.querySelector('label:has(input:checked)') ?? null);
	});
</script>

<!-- Native radio buttons: keyboard and screen readers work without extra code. -->
<fieldset aria-describedby={error ? `${id}-error` : undefined}>
	<legend class={{ 'visually-hidden': quiet }}>{label}</legend>
	<div class="segments">
		<span class="marker" bind:this={marker}></span>
		{#each options as option (option.value)}
			<label lang={option.lang}>
				<input type="radio" name={name ?? id} value={option.value} bind:group={value} />
				<span>{option.label}</span>
			</label>
		{/each}
	</div>
	{#if error}<p id="{id}-error">{error}</p>{/if}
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
		position: relative;
		isolation: isolate;
		display: flex;
		flex-wrap: wrap;
		gap: 2px;
		padding: 2px;
		border-radius: var(--radius-control);
		background: var(--control-track);
	}
	label {
		position: relative;
		flex: 1 1 6rem;
		display: flex;
		align-items: center;
		justify-content: center;
		min-height: var(--tap);
		padding-inline: var(--space-2);
		border-radius: calc(var(--radius-control) - 2px);
		font-size: var(--text-callout);
		font-weight: 500;
		text-align: center;
		cursor: pointer;
	}
	input {
		position: absolute;
		inset: 0;
		opacity: 0;
		margin: 0;
		cursor: pointer;
	}
	p {
		margin-top: var(--space-1);
		font-size: var(--text-footnote);
		color: var(--danger);
	}
	label:has(input:checked) {
		font-weight: 600;
	}
	.marker,
	.segments:not(:global([data-gliding])) label:has(input:checked) {
		background: var(--control-thumb);
		box-shadow: var(--shadow-control);
	}
	.marker {
		border-radius: calc(var(--radius-control) - 2px);
	}
	label:has(input:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: 1px;
	}
</style>
