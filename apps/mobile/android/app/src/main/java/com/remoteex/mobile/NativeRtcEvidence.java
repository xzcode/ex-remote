package com.remoteex.mobile;

import java.util.Locale;
import java.util.Map;
import org.webrtc.RTCStats;
import org.webrtc.RTCStatsReport;

// The same connected-certificate gate is used in the native viewer and the
// device-only media fixture. Missing or conflicting evidence is not success.
final class NativeRtcEvidence {
    static final class Observed {
        final String local,remote;
        final boolean relayBoth;
        Observed(String local,String remote,boolean relayBoth){this.local=local;this.remote=remote;this.relayBoth=relayBoth;}
    }
    private static String certificate(RTCStats cert){
        if(cert==null||!"certificate".equals(cert.getType()))return null;
        Map<String,Object> m=cert.getMembers();Object f=m.get("fingerprint"),alg=m.get("fingerprintAlgorithm");
        if(!(f instanceof String)||!"sha-256".equalsIgnoreCase(String.valueOf(alg))||!((String)f).matches("(?i)([0-9a-f]{2}:){31}[0-9a-f]{2}"))return null;
        return ((String)f).replace(":","").toLowerCase(Locale.ROOT);
    }
    static Observed observe(RTCStatsReport report,String expectedLocal,String expectedRemote,boolean force){
        Map<String,RTCStats> rows=report.getStatsMap();RTCStats transport=null;
        for(RTCStats s:rows.values())if("transport".equals(s.getType())&&"connected".equals(s.getMembers().get("dtlsState"))){
            if(transport!=null)throw new IllegalStateException("Multiple connected DTLS transports");
            transport=s;
        }
        if(transport==null)return null;
        Map<String,Object> m=transport.getMembers();
        String local=certificate(rows.get(m.get("localCertificateId"))),remote=certificate(rows.get(m.get("remoteCertificateId")));
        if(local==null||remote==null)return null;
        if(!local.equals(expectedLocal)||!remote.equals(expectedRemote))throw new IllegalStateException("Connected certificate differs from reviewed SDP");
        RTCStats pair=rows.get(m.get("selectedCandidatePairId"));boolean both=false;
        if(pair!=null&&"candidate-pair".equals(pair.getType())&&"succeeded".equals(pair.getMembers().get("state"))){
            RTCStats l=rows.get(pair.getMembers().get("localCandidateId")),r=rows.get(pair.getMembers().get("remoteCandidateId"));
            both=l!=null&&r!=null&&"relay".equals(l.getMembers().get("candidateType"))&&"relay".equals(r.getMembers().get("candidateType"));
        }
        if(force&&!both)return null;
        return new Observed(local,remote,both);
    }
    private NativeRtcEvidence(){}
}
