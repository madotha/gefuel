<script lang="ts">
	interface Props {
		/** One or two letters. */
		text: string;
		large?: boolean;
	}

	let { text, large = false }: Props = $props();
</script>

<!-- Decoration only: the name stands next to it. -->
<span class={{ large }} aria-hidden="true">{text}</span>

<style>
	span {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 2.5rem;
		height: 2.5rem;
		border-radius: 50%;
		background: var(--tint);
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 700;
		letter-spacing: 0.02em;
	}
	.large {
		width: 3rem;
		height: 3rem;
		font-size: var(--text-body);
	}
</style>
