<script lang="ts">
	import { ISSUES, LICENCE, PROJECT, plainAddress } from '#lib/about/links.ts';
	import { backTo } from '#lib/nav.ts';
	import AllChanges from '#lib/news/AllChanges.svelte';
	import { newsFor } from '#lib/news/news.ts';
	import NewsList from '#lib/news/NewsList.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, desktop, Disclosure, ListGroup, Logo, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');

	// An account stored on this device by an older version has no address yet (start without a connection).
	const news = $derived(data.me ? newsFor(data.me) : []);
	const source = $derived(data.me?.source_url ?? PROJECT);
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.about_title()} onback={back} backLabel={m.more_title()} section />

		{#if !desktop.current}<div class="brand"><Logo size={64} /></div>{/if}

		<ListGroup>
			{#if desktop.current}
				<Cell>
					<div class="version">
						<Logo size={64} />
						<p>
							<strong>{m.app_name()} {data.me.app_version}</strong>
							<span>{m.about_version_of()}</span>
						</p>
					</div>
				</Cell>
			{:else}
				<Cell label={m.about_version()} value={data.me.app_version} />
			{/if}
		</ListGroup>

		{#each news.slice(0, 1) as release (release.version)}
			<section class="news">
				<h2>{m.news_title({ version: release.version })}</h2>
				<div class="card">
					<div class="lines"><NewsList {release} /></div>
					<div class="all">
						<AllChanges release={release.version} running={data.me.app_version} />
					</div>
					{#if news.length > 1}
						<Disclosure label={m.news_earlier()}>
							{#each news.slice(1) as earlier (earlier.version)}
								<div class="lines earlier">
									<h3>{m.news_title({ version: earlier.version })}</h3>
									<NewsList release={earlier} />
								</div>
							{/each}
						</Disclosure>
					{/if}
				</div>
			</section>
		{/each}

		<ListGroup
			header={desktop.current ? m.about_project() : undefined}
			footer={m.about_links_note()}
		>
			<Cell
				label={m.about_source()}
				hint={plainAddress(source)}
				href={source}
				external={m.about_opens()}
			/>
			<Cell
				label={m.about_licence()}
				hint={m.about_licence_hint()}
				href={LICENCE}
				external={m.about_opens()}
			/>
			<Cell
				label={m.about_report()}
				hint={m.about_report_hint()}
				href={ISSUES}
				external={m.about_opens()}
			/>
		</ListGroup>
	</main>
{/if}

<style>
	.news {
		margin-block: var(--space-5) var(--space-4);
	}
	h2 {
		margin-bottom: var(--space-2);
		padding-inline: var(--space-1);
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
	}
	h3 {
		margin-bottom: var(--space-2);
		font-size: var(--text-body);
		font-weight: 700;
	}
	.lines {
		padding: var(--space-4) var(--space-4) 0;
	}
	.earlier {
		padding-block: var(--space-2) var(--space-4);
	}
	.all {
		padding: var(--space-1) var(--space-4) var(--space-2);
	}
	.all + :global(details) {
		border-top: 0.5px solid var(--separator);
	}
	.version {
		display: flex;
		align-items: center;
		gap: var(--space-5);
		padding: var(--space-2) var(--space-1);
		color: var(--accent-text);
	}
	.version p {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.version strong {
		font-size: var(--text-title);
		font-weight: 800;
		color: var(--text);
	}
	.version span {
		font-size: var(--text-callout);
		color: var(--text-secondary);
	}
</style>
