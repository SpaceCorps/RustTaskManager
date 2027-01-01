"""Original synthetic policy fixtures; never request a real token or signature."""
import hashlib
import json
from pathlib import Path
import struct
import tempfile
import unittest
import zipfile
import admit as a

TAG="v0.1.4"
SOURCE="a"*40
RUN=123
ID=456

def pe(machine):
    b=bytearray(512)
    b[:2]=b"MZ"
    struct.pack_into("<I",b,60,64)
    b[64:68]=b"PE\0\0"
    struct.pack_into("<HH",b,68,machine,1)
    struct.pack_into("<HHH",b,84,240,2,0x20B)
    struct.pack_into("<I",b,64+24+108,16)
    return bytes(b)

def fixture():
    files={name:pe(machine) for name,machine in a.FILES.items()}
    manifest={"schema":1,"repository_id":a.REPO_ID,"source_tag":TAG,"source_commit":SOURCE,
              "run_id":RUN,"files":[{"path":name,"size":len(data),"sha256":hashlib.sha256(data).hexdigest()}
                                       for name,data in files.items()]}
    return files,manifest

def encoded(m):
    raw=json.dumps(m,separators=(",",":")).encode()
    return raw,hashlib.sha256(raw).hexdigest()

def caller():
    return {"CALLER_REPO":a.REPO,"CALLER_REPO_ID":str(a.REPO_ID),"CALLER_OWNER_ID":str(a.OWNER_ID),
            "CALLER_REF":"refs/tags/"+TAG,"CALLER_SHA":SOURCE,"CALLER_EVENT":"workflow_dispatch",
            "CALLER_WORKFLOW":f"{a.REPO}/{a.CALLER}@refs/tags/{TAG}",
            "BUILD_RUN_ID":str(RUN),"ARTIFACT_ID":str(ID),"MANIFEST_SHA256":"b"*64}

class PolicyTests(unittest.TestCase):
    def test_exact_caller_only(self):
        env=caller()
        self.assertEqual(a.context(env),(TAG,SOURCE,RUN,ID,"b"*64))
        for key,bad in (("CALLER_REPO","SpaceCorps/other"),("CALLER_REPO_ID","123"),
            ("CALLER_OWNER_ID","123"),("CALLER_REF","refs/heads/main"),("CALLER_REF","refs/tags/v01.2.3"),
            ("CALLER_REF","refs/tags/v1.2.3-rc"),("CALLER_EVENT","pull_request"),
            ("CALLER_WORKFLOW",f"{a.REPO}/.github/workflows/release.yml@refs/tags/{TAG}"),
            ("CALLER_SHA","main"),("BUILD_RUN_ID","-1"),("MANIFEST_SHA256","x"*64)):
            with self.subTest(key=key,bad=bad), self.assertRaises(a.Refused):
                a.context({**env,key:bad})

    def test_exact_completed_producer(self):
        run={"id":RUN,"path":a.PRODUCER,"event":"push","head_branch":TAG,"head_sha":SOURCE,
             "status":"completed","conclusion":"success","repository":{"id":a.REPO_ID},
             "head_repository":{"id":a.REPO_ID}}
        a.run_metadata(run,TAG,SOURCE,RUN)
        for key,bad in (("path",a.CALLER),("event","pull_request"),("head_branch","main"),
                        ("head_sha","b"*40),("conclusion","failure"),("status","in_progress"),
                        ("head_repository",{"id":1})):
            with self.subTest(key=key),self.assertRaises(a.Refused):
                a.run_metadata({**run,key:bad},TAG,SOURCE,RUN)

    def test_artifact_exact_run_and_digest(self):
        artifact={"id":ID,"name":a.ARTIFACT,"expired":False,"size_in_bytes":1234,
                  "workflow_run":{"id":RUN,"head_sha":SOURCE},"digest":"sha256:"+"c"*64}
        self.assertEqual(a.artifact_metadata(artifact,ID,RUN,SOURCE),(1234,"c"*64))
        for key,bad in (("id",1),("name","arbitrary"),("expired",True),("size_in_bytes",a.MAX_ARCHIVE+1),
                        ("workflow_run",{"id":RUN+1,"head_sha":SOURCE}),("digest",None)):
            with self.subTest(key=key),self.assertRaises(a.Refused):
                a.artifact_metadata({**artifact,key:bad},ID,RUN,SOURCE)

    def test_manifest_strict_schema_digest_paths_and_size(self):
        _,data=fixture()
        raw,digest=encoded(data)
        self.assertEqual(set(a.manifest(raw,digest,TAG,SOURCE,RUN)),set(a.FILES))
        with self.assertRaises(a.Refused):
            a.manifest(raw,"0"*64,TAG,SOURCE,RUN)
        for key,bad in (("repository_id",True),("source_tag","v0.1.3"),("source_commit","0"*40),
                        ("run_id",RUN+1),("schema",True)):
            raw,digest=encoded({**data,key:bad})
            with self.assertRaises(a.Refused):
                a.manifest(raw,digest,TAG,SOURCE,RUN)
        for key,bad in (("path","../setup.exe"),("path",data["files"][1]["path"]),
                        ("size",a.MAX_PE+1),("sha256","wrong")):
            files=[dict(x) for x in data["files"]]
            files[0][key]=bad
            raw,digest=encoded({**data,"files":files})
            with self.assertRaises(a.Refused):
                a.manifest(raw,digest,TAG,SOURCE,RUN)
        duplicate=raw.replace(b'"schema":1',b'"schema":1,"schema":1',1)
        with self.assertRaises(a.Refused):
            a.unique_json(duplicate)

    def create_zip(self,root,files,data,extra=None):
        raw,digest=encoded(data)
        archive=root/"candidate.zip"
        with zipfile.ZipFile(archive,"w",zipfile.ZIP_DEFLATED) as z:
            z.writestr("manifest.json",raw)
            for k,v in files.items():
                z.writestr(k,v)
            if extra:
                z.writestr(*extra)
        out=root/"out"
        out.mkdir()
        return archive,out,digest

    def test_exact_zip_and_actual_machine_headers(self):
        files,data=fixture()
        with tempfile.TemporaryDirectory() as d:
            archive,out,digest=self.create_zip(Path(d),files,data)
            self.assertEqual(set(a.extract_candidate(archive,out,digest,TAG,SOURCE,RUN)),set(a.FILES))
            self.assertEqual((out/"windows-arm64/rtm.exe").read_bytes(),files["windows-arm64/rtm.exe"])

    def test_zip_extra_traversal_and_forged_bytes_are_refused(self):
        for extra in (("../outside.exe",b"bad"),("windows-x64/unexpected.exe",b"bad")):
            files,data=fixture()
            with tempfile.TemporaryDirectory() as d:
                archive,out,digest=self.create_zip(Path(d),files,data,extra)
                with self.assertRaises(a.Refused):
                    a.extract_candidate(archive,out,digest,TAG,SOURCE,RUN)
                self.assertFalse((Path(d)/"outside.exe").exists())
        files,data=fixture()
        key="windows-x64/rtm.exe"
        files[key]=pe(0xAA64)
        # Recompute file digest honestly; architecture still must be rejected.
        next(f for f in data["files"] if f["path"]==key)["sha256"]=hashlib.sha256(files[key]).hexdigest()
        with tempfile.TemporaryDirectory() as d:
            archive,out,digest=self.create_zip(Path(d),files,data)
            with self.assertRaises(a.Refused):
                a.extract_candidate(archive,out,digest,TAG,SOURCE,RUN)
        files,data=fixture()
        files[key]=b"x"*len(files[key])
        with tempfile.TemporaryDirectory() as d:
            archive,out,digest=self.create_zip(Path(d),files,data)
            with self.assertRaises(a.Refused):
                a.extract_candidate(archive,out,digest,TAG,SOURCE,RUN)

    def test_zip64_locator_refused_even_when_classic_fields_look_valid(self):
        files,data=fixture()
        with tempfile.TemporaryDirectory() as d:
            archive,out,digest=self.create_zip(Path(d),files,data)
            raw=archive.read_bytes()
            at=raw.rfind(b"PK\x05\x06")
            classic=bytearray(raw[at:])
            cd_size=struct.unpack_from("<I",classic,12)[0]
            # The locator makes zipfile consider an independent ZIP64
            # directory record even though classic counts are exactly five.
            # Classic size includes the appended record and locator.
            record=struct.pack("<4sQHHIIQQQQ",b"PK\x06\x06",44,45,45,0,0,5,5,0x10000000,0)
            locator=struct.pack("<4sIQI",b"PK\x06\x07",0,at,1)
            struct.pack_into("<I",classic,12,cd_size+len(record)+len(locator))
            archive.write_bytes(raw[:at]+record+locator+classic)
            with self.assertRaisesRegex(a.Refused,"ZIP64 locator"):
                a.zip_preflight(archive)

    def test_nul_suffix_member_cannot_alias_expected_filename(self):
        files,data=fixture()
        name="windows-x64/rtm.exe"
        hostile=name+"Xsuffix"
        files[hostile]=files.pop(name)
        with tempfile.TemporaryDirectory() as d:
            archive,out,digest=self.create_zip(Path(d),files,data)
            raw=archive.read_bytes()
            renamed=hostile.encode("ascii")
            require_count=raw.count(renamed)
            self.assertEqual(require_count,2) # local and central filenames
            archive.write_bytes(raw.replace(renamed,name.encode("ascii")+b"\0suffix"))
            with zipfile.ZipFile(archive) as z:
                aliased=z.getinfo(name)
                self.assertEqual(aliased.filename,name)
                self.assertNotEqual(aliased.orig_filename,aliased.filename)
            with self.assertRaisesRegex(a.Refused,"unsupported archive entry type"):
                a.extract_candidate(archive,out,digest,TAG,SOURCE,RUN)

    def test_existing_certificate_directory_is_not_unsigned(self):
        files,data=fixture()
        key="windows-x64/rtm.exe"
        b=bytearray(files[key])
        struct.pack_into("<II",b,64+24+112+4*8,400,16)
        files[key]=bytes(b)
        next(f for f in data["files"] if f["path"]==key)["sha256"]=hashlib.sha256(files[key]).hexdigest()
        with tempfile.TemporaryDirectory() as d:
            archive,out,digest=self.create_zip(Path(d),files,data)
            with self.assertRaises(a.Refused):
                a.extract_candidate(archive,out,digest,TAG,SOURCE,RUN)

    def test_zip_directory_preflight_refuses_forged_member_count(self):
        files,data=fixture()
        with tempfile.TemporaryDirectory() as d:
            archive,out,digest=self.create_zip(Path(d),files,data)
            raw=bytearray(archive.read_bytes())
            at=raw.rfind(b"PK\x05\x06")
            struct.pack_into("<HH",raw,at+8,65535,65535)
            archive.write_bytes(raw)
            with self.assertRaises(a.Refused):
                a.extract_candidate(archive,out,digest,TAG,SOURCE,RUN)

if __name__=="__main__":
    unittest.main()
