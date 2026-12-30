// Reads `docker compose config --format json` from its input and fails unless that install makes no network and joins none:
// ./dev restore-check asks before it starts anything. Compose leaves networks that nobody uses out of the config, and
// gives a service without `networks` and `network_mode` the default one.
import { readFileSync } from 'node:fs';

const { services = {}, networks = {} } = JSON.parse(readFileSync(0, 'utf8'));
const wrong = Object.keys(networks ?? {}).map((name) => `the network "${name}" would be made`);
for (const [name, service] of Object.entries(services)) {
	const joined = Object.keys(service.networks ?? {});
	if (joined.length > 0) wrong.push(`${name} joins ${joined.join(', ')}`);
	if (!['none', 'service:db'].includes(service.network_mode))
		wrong.push(`${name} has network_mode ${service.network_mode ?? '(none given)'}`);
}
if (services.db?.network_mode !== 'none') wrong.push('db is not without a network');
for (const line of wrong) console.error(`  FAIL ${line}`);
if (wrong.length === 0)
	console.log(`  ok   none of the ${Object.keys(services).length} services has a network`);
process.exitCode = wrong.length === 0 ? 0 : 1;
