<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Logo } from '#lib/ui/index.ts';

	let { onclose }: { onclose: () => void } = $props();
</script>

<section class="card" aria-labelledby="install-hint">
	<span class="logo"><Logo size={36} /></span>
	<div>
		<h2 id="install-hint">{m.install_hint_title()}</h2>
		<p>{m.install_hint_text()}</p>
		<div class="buttons">
			<Button variant="tinted" href={resolve('/install')}>{m.install_hint_how()}</Button>
			<Button variant="plain" onclick={onclose}>{m.install_hint_close()}</Button>
		</div>
	</div>
</section>

<style>
	section {
		display: flex;
		align-items: flex-start;
		gap: var(--space-3);
		padding: 0.875rem var(--space-4);
	}
	.logo {
		flex: none;
		color: var(--accent-text);
	}
	section > div {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	h2 {
		font-size: var(--text-body);
		font-weight: 600;
	}
	p {
		margin: 2px 0 var(--space-3);
		font-size: var(--text-callout);
		color: var(--text-secondary);
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
</style>
