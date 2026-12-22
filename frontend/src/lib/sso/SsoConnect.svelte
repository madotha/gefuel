<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, redirectFor, type LinkReturn } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Notice } from '#lib/ui/index.ts';
	import { goToProvider } from './provider.ts';
	import Reauthenticate from './Reauthenticate.svelte';
	import { resume } from './resume.ts';

	interface Props {
		/** The provider's name for the button. */
		provider: string;
		/** Where the provider sends the browser back to. */
		returnTo: LinkReturn;
	}

	let { provider, returnTo }: Props = $props();

	// password: the server wants the password typed again first (step-up).
	let phase = $state<'idle' | 'password'>('idle');
	let busy = $state(false);
	let message = $state('');

	async function connect() {
		busy = true;
		message = '';
		try {
			const { authorization_url } = await api.oidcLink(returnTo);
			resume.drop();
			// To the provider; it sends the browser back to the callback, which returns here.
			if (!goToProvider(authorization_url)) message = m.error_provider_address();
		} catch (caught) {
			const failure = failureOf(caught);
			if (failure.kind === 'problem' && failure.code === 'reauthentication_required') {
				phase = 'password';
				return;
			}
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			message = failureMessage(failure);
		} finally {
			busy = false;
		}
	}

	async function confirmed() {
		phase = 'idle';
		await connect();
	}
</script>

{#if phase === 'password'}
	<Reauthenticate {returnTo} ondone={confirmed} oncancel={() => (phase = 'idle')} />
{:else}
	{#if message}<Notice>{message}</Notice>{/if}
	<div class="actions">
		<Button onclick={connect} disabled={busy}>{m.sso_connect({ provider })}</Button>
	</div>
{/if}
