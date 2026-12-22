<script lang="ts">
	import { TextField } from '#lib/ui/index.ts';

	interface Props {
		label: string;
		value?: string;
		hint?: string;
		error?: string;
		required?: boolean;
	}

	let { label, value = $bindable(''), hint, error, required = false }: Props = $props();

	const id = $props.id();
	// Proposals only; any ISO 4217 code can be typed.
	const common = ['CHF', 'EUR', 'USD', 'GBP', 'SEK', 'NOK', 'DKK', 'PLN', 'CZK', 'HUF'];
</script>

<TextField
	{label}
	bind:value
	list="{id}-common"
	maxlength={3}
	autocomplete="off"
	autocapitalize="characters"
	spellcheck="false"
	{hint}
	{error}
	{required}
/>
<datalist id="{id}-common">
	{#each common as code (code)}<option value={code}></option>{/each}
</datalist>
