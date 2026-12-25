<script lang="ts">
	import { Icon } from '#lib/ui/index.ts';

	/** One answer of several, as a row of a list. */
	interface Props {
		name: string;
		label: string;
		hint?: string;
		checked: boolean;
		onchoose: () => void;
	}

	let { name, label, hint, checked, onchoose }: Props = $props();
</script>

<li>
	<label>
		<input type="radio" {name} {checked} onchange={onchoose} />
		<span class="text">
			<span class="name">{label}</span>
			{#if hint}<span class="hint">{hint}</span>{/if}
		</span>
		<span class="check"><Icon name="check" size={24} weight={3} /></span>
	</label>
</li>

<style>
	label {
		position: relative;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-height: 3.5rem;
		padding: var(--space-2) var(--space-4);
		border-radius: var(--radius);
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	li:not(:first-child) {
		border-top: 1px solid var(--separator);
	}
	label:has(input:checked) {
		background: var(--tint);
	}
	label:has(input:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: -3px;
	}
	input {
		position: absolute;
		inset: 0;
		margin: 0;
		opacity: 0;
		cursor: pointer;
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name {
		font-weight: 600;
	}
	.hint {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.check {
		display: flex;
		color: var(--accent-text);
		visibility: hidden;
	}
	label:has(input:checked) .check {
		visibility: visible;
	}
</style>
