<script lang="ts">
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { thisDevice, type DeviceKind } from '#lib/pwa/device.ts';
	import { install, installNow } from '#lib/pwa/install.svelte.ts';
	import { Button, Logo, Notice, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');
	const own = thisDevice();

	// The menu entries as the makers' help pages name them (support.apple.com, support.google.com); check them when a
	// new version of iOS or Chrome changes its menus.
	const steps: Record<DeviceKind, { name: string; list: string[]; note: string }> = {
		ios: {
			name: m.install_ios(),
			list: [m.install_ios_1(), m.install_ios_2(), m.install_ios_3(), m.install_ios_4()],
			note: m.install_ios_note()
		},
		android: {
			name: m.install_android(),
			list: [m.install_android_1(), m.install_android_2(), m.install_android_3()],
			note: m.install_android_note()
		},
		desktop: {
			name: m.install_desktop(),
			list: [m.install_desktop_1(), m.install_desktop_2()],
			note: m.install_desktop_note()
		}
	};
	const kinds: DeviceKind[] = ['ios', 'android', 'desktop'];
	const order = [own, ...kinds.filter((kind) => kind !== own)].map((kind) => ({
		kind,
		...steps[kind]
	}));
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.install_title()} onback={back} backLabel={m.action_back()} section />

		<section class="card intro">
			<span class="logo"><Logo size={56} /></span>
			<div>
				<p>{m.install_intro()}</p>
				{#if install.prompt}
					<Button onclick={() => void installNow()}>{m.install_now()}</Button>
				{/if}
			</div>
		</section>
		{#if !window.isSecureContext}<Notice tone="warning">{m.insecure_install()}</Notice>{/if}
		{#if install.installed}<Notice tone="info">{m.install_done()}</Notice>{/if}

		{#each order as { kind, name, list, note } (kind)}
			<section class="steps" aria-labelledby="install-{kind}">
				<h2 id="install-{kind}">{kind === own ? m.install_own({ device: name }) : name}</h2>
				<div class="card">
					<!-- On the computer the entries are two ways, not steps. -->
					<svelte:element this={kind === 'desktop' ? 'ul' : 'ol'} class="list">
						{#each list as step (step)}<li>{step}</li>{/each}
					</svelte:element>
				</div>
				<p class="note">{note}</p>
			</section>
		{/each}
	</main>
{/if}

<style>
	.intro {
		display: flex;
		align-items: center;
		gap: var(--space-4);
		margin-bottom: var(--space-4);
		padding: var(--space-4);
	}
	.logo {
		flex: none;
		color: var(--accent-text);
	}
	.intro div {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--space-3);
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.steps {
		margin-block: var(--space-5) var(--space-4);
	}
	h2 {
		margin-bottom: var(--space-2);
		padding-inline: var(--space-1);
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}
	.steps .card {
		padding: var(--space-4);
	}
	.list {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		margin: 0;
		padding-inline-start: 1.5rem;
	}
	li {
		padding-inline-start: var(--space-1);
		overflow-wrap: anywhere;
	}
	li::marker {
		color: var(--accent-text);
		font-weight: 700;
	}
	.note {
		margin-top: var(--space-2);
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
