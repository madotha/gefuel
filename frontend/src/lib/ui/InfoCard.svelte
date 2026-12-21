<script lang="ts">
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	interface Props {
		icon: IconName;
		title: string;
		text: string;
	}

	let { icon, title, text }: Props = $props();
</script>

<section class="card">
	<span class="icon"><Icon name={icon} size={22} /></span>
	<div>
		<h2>{title}</h2>
		<p>{text}</p>
	</div>
</section>

<style>
	section {
		display: flex;
		align-items: flex-start;
		gap: var(--space-3);
		padding: 0.875rem var(--space-4);
	}
	.icon {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 2.5rem;
		height: 2.5rem;
		border-radius: 50%;
		background: var(--tint);
		color: var(--accent-text);
	}
	div {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	h2 {
		font-size: var(--text-body);
		font-weight: 600;
	}
	p {
		margin-top: 2px;
		font-size: var(--text-callout);
		color: var(--text-secondary);
	}
</style>
