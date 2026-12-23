<script lang="ts">
	import { ISSUES, LICENCE, PROJECT, plainAddress, releaseNotes } from '#lib/about/links.ts';
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup, Logo, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');

	// An account stored on this device by an older version has no address yet (start without a connection).
	const source = $derived(data.me?.source_url ?? PROJECT);
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.about_title()} onback={back} backLabel={m.more_title()} />

		<div class="brand"><Logo size={64} /></div>

		<ListGroup>
			<Cell label={m.about_version()} value={data.me.app_version} />
			<Cell
				label={m.about_news()}
				href={releaseNotes(data.me.app_version)}
				external={m.about_opens()}
			/>
		</ListGroup>

		<ListGroup footer={m.about_links_note()}>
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
