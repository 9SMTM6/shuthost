import { demo, isDemoMode } from '../demo';
import { ApiFetchUnauthorizedError, apiFetch } from '../utils';

/**
 * Take or release the web-interface lease for a host. In demo mode the
 * request is routed to the in-memory demo backend instead of the API.
 */
export const updateLease = async (
    hostName: string,
    action: 'take' | 'release',
) => {
    if (isDemoMode) return demo.updateLease(hostName, action);
    try {
        await apiFetch(`/api/lease/${hostName}/${action}`, {
            method: 'POST',
        });
    } catch (err) {
        if (err instanceof ApiFetchUnauthorizedError) return;
        console.error(`Failed to ${action} lease for ${hostName}:`, err);
    }
};
