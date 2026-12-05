CREATE EXTENSION IF NOT EXISTS fasttrun WITH SCHEMA public;
CREATE EXTENSION IF NOT EXISTS fulleq WITH SCHEMA public;
CREATE EXTENSION IF NOT EXISTS mchar WITH SCHEMA public;
CREATE FUNCTION public.binrowver(p1 integer) RETURNS bytea
    LANGUAGE plpgsql
    AS $$
 DECLARE
 bytearea BYTEA;
 BEGIN
 bytearea := SET_BYTE('\\000\\000\\000\\000\\000\\000\\000\\000'::bytea, 4, MOD(P1 / 16777216, 256));
 bytearea := SET_BYTE(bytearea, 5, MOD(P1 / 65536, 256));
 bytearea := SET_BYTE(bytearea, 6, MOD(P1 / 256, 256));
 bytearea := SET_BYTE(bytearea, 7, MOD(P1, 256));
 RETURN bytearea;
 END;$$;
CREATE FUNCTION public.btrim(bdata bytea, blen integer) RETURNS bytea
    LANGUAGE plpgsql
    AS $$
   DECLARE
       ln int;
       res bytea;
   BEGIN
       ln := length(bdata);
       if ln < blen then
          res := bdata;
          for i in ln .. blen - 1
          loop
               res := res || '\\000';
          end loop;
          return res;
       elsif ln > blen then
          return substring(bdata from 1 for blen);
       else
          return bdata;
       end if;
  END;$$;
CREATE FUNCTION public.datediff(character varying, timestamp without time zone, timestamp without time zone) RETURNS integer
    LANGUAGE plpgsql
    AS $_$
    DECLARE
     arg_mode alias for $1;
     arg_d2 alias for $2;
     arg_d1 alias for $3;
    BEGIN
    if arg_mode = 'SECOND' then
     return date_part('epoch',arg_d1) - date_part('epoch',arg_d2) ;
    elsif arg_mode = 'MINUTE' then
     return floor((date_part('epoch',arg_d1) - date_part('epoch',arg_d2)) / 60);
    elsif arg_mode = 'HOUR' then
     return floor((date_part('epoch',arg_d1) - date_part('epoch',arg_d2)) /3600);
    elsif arg_mode = 'DAY' then
     return cast(arg_d1 as date) - cast(arg_d2 as date);
    elsif arg_mode = 'WEEK' then
            return floor( ( cast(arg_d1 as date) - cast(arg_d2 as date) ) / 7.0);
    elsif arg_mode = 'MONTH' then
     return 12 * (date_part('year',arg_d1) - date_part('year',arg_d2))
          + date_part('month',arg_d1) - date_part('month',arg_d2);
    elsif arg_mode = 'QUARTER' then
     return 4 * (date_part('year',arg_d1) - date_part('year',arg_d2))
          + date_part('quarter',arg_d1) - date_part('quarter',arg_d2);
    elsif arg_mode = 'YEAR' then
     return (date_part('year',arg_d1) - date_part('year',arg_d2));
   end if;
    END
    $_$;
CREATE FUNCTION public.datediff2(character varying, timestamp without time zone, timestamp without time zone) RETURNS integer
    LANGUAGE plpgsql
    AS $_$
    DECLARE
     arg_mode alias for $1;
     arg_d2 alias for $2;
     arg_d1 alias for $3;
    BEGIN
    if arg_mode = 'SECOND' then
     return date_part('epoch',arg_d1) - date_part('epoch',arg_d2) ;
    elsif arg_mode = 'MINUTE' then
     return trunc((date_part('epoch',arg_d1) - date_part('epoch',arg_d2)) / 60);
    elsif arg_mode = 'HOUR' then
     return trunc((date_part('epoch',arg_d1) - date_part('epoch',arg_d2)) /3600);
    elsif arg_mode = 'DAY' then
     return cast(arg_d1 as date) - cast(arg_d2 as date);
    elsif arg_mode = 'WEEK' then
            return trunc( ( cast(arg_d1 as date) - cast(arg_d2 as date) ) / 7.0);
    elsif arg_mode = 'MONTH' then
     return 12 * (date_part('year',arg_d1) - date_part('year',arg_d2))
          + date_part('month',arg_d1) - date_part('month',arg_d2);
    elsif arg_mode = 'QUARTER' then
     return 4 * (date_part('year',arg_d1) - date_part('year',arg_d2))
          + date_part('quarter',arg_d1) - date_part('quarter',arg_d2);
    elsif arg_mode = 'YEAR' then
     return (date_part('year',arg_d1) - date_part('year',arg_d2));
   end if;
    END
    $_$;
CREATE FUNCTION public.state_max_bool(st boolean, inp boolean) RETURNS boolean
    LANGUAGE plpgsql
    AS $$
    BEGIN
         if inp is null
         then
             return st;
         elseif st is null or not st
         then
            return inp;
         else
            return true;
         end if;
    END;$$;
CREATE FUNCTION public.state_max_bytea(st bytea, inp bytea) RETURNS bytea
    LANGUAGE plpgsql
    AS $$
    BEGIN
         if st is null
         then
            return inp;
         elseif st<inp then
            return inp;
         else
            return st;
         end if;
    END;$$;
CREATE FUNCTION public.state_min_bool(st boolean, inp boolean) RETURNS boolean
    LANGUAGE plpgsql
    AS $$
    BEGIN
         if inp is null
         then
             return st;
         elseif st is null or st
         then
            return inp;
         else
            return false;
         end if;
    END;$$;
CREATE FUNCTION public.state_min_bytea(st bytea, inp bytea) RETURNS bytea
    LANGUAGE plpgsql
    AS $$
    BEGIN
         if st is null
         then
            return inp;
         elseif st>inp then
            return inp;
         else
            return st;
         end if;
    END;$$;
CREATE FUNCTION public.vassn(boolean) RETURNS integer
    LANGUAGE plpgsql
    AS $_$
DECLARE bexpr alias for $1;
BEGIN
if bexpr
then return 0;
else return 2000000000;
end if;
END
$_$;
CREATE AGGREGATE public.max(boolean) (
    SFUNC = public.state_max_bool,
    STYPE = boolean
);
CREATE AGGREGATE public.max(bytea) (
    SFUNC = public.state_max_bytea,
    STYPE = bytea
);
CREATE AGGREGATE public.min(boolean) (
    SFUNC = public.state_min_bool,
    STYPE = boolean
);
CREATE AGGREGATE public.min(bytea) (
    SFUNC = public.state_min_bytea,
    STYPE = bytea
);
CREATE TABLE public._accopt (
    _mdid bytea NOT NULL,
    _extid bytea NOT NULL,
    _pdupdmode numeric(1,0) NOT NULL
);
ALTER TABLE ONLY public._accopt ALTER COLUMN _mdid SET STORAGE PLAIN;
ALTER TABLE ONLY public._accopt ALTER COLUMN _extid SET STORAGE PLAIN;
CREATE TABLE public._bots (
    _id bytea NOT NULL,
    _clientid public.mvarchar(100) NOT NULL,
    _ecsuserid public.mvarchar(100) NOT NULL,
    _mdbotid bytea NOT NULL,
    _ibusername public.mvarchar(100),
    _param bytea NOT NULL,
    _predefined boolean NOT NULL,
    _needsupdate boolean
);
ALTER TABLE ONLY public._bots ALTER COLUMN _id SET STORAGE PLAIN;
ALTER TABLE ONLY public._bots ALTER COLUMN _mdbotid SET STORAGE PLAIN;
CREATE TABLE public._chrcopt (
    _mdid bytea NOT NULL,
    _extid bytea NOT NULL,
    _pdupdmode numeric(1,0) NOT NULL
);
ALTER TABLE ONLY public._chrcopt ALTER COLUMN _mdid SET STORAGE PLAIN;
ALTER TABLE ONLY public._chrcopt ALTER COLUMN _extid SET STORAGE PLAIN;
CREATE TABLE public._ckindsopt (
    _mdid bytea NOT NULL,
    _extid bytea NOT NULL,
    _pdupdmode numeric(1,0) NOT NULL
);
ALTER TABLE ONLY public._ckindsopt ALTER COLUMN _mdid SET STORAGE PLAIN;
ALTER TABLE ONLY public._ckindsopt ALTER COLUMN _extid SET STORAGE PLAIN;
CREATE TABLE public._commonsettings (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._commonsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._datahistoryafterwritequeue (
    _metadataid bytea NOT NULL,
    _historydataid bytea NOT NULL,
    _versionnumber numeric(9,0) NOT NULL
);
ALTER TABLE ONLY public._datahistoryafterwritequeue ALTER COLUMN _metadataid SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistoryafterwritequeue ALTER COLUMN _historydataid SET STORAGE PLAIN;
CREATE TABLE public._datahistorylatestversions (
    _metadataid bytea NOT NULL,
    _dataid bytea NOT NULL,
    _historydataid bytea NOT NULL,
    _versionnumber numeric(9,0) NOT NULL,
    _content bytea NOT NULL
);
ALTER TABLE ONLY public._datahistorylatestversions ALTER COLUMN _metadataid SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistorylatestversions ALTER COLUMN _dataid SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistorylatestversions ALTER COLUMN _historydataid SET STORAGE PLAIN;
CREATE TABLE public._datahistorymetadata (
    _metadataid bytea NOT NULL,
    _issettings boolean NOT NULL,
    _isactual boolean NOT NULL,
    _metadataversionnumber numeric(9,0) NOT NULL,
    _content bytea NOT NULL,
    _isextensions boolean NOT NULL,
    _actiononaccept numeric(1,0) NOT NULL
);
ALTER TABLE ONLY public._datahistorymetadata ALTER COLUMN _metadataid SET STORAGE PLAIN;
CREATE TABLE public._datahistoryqueue0 (
    _metadataid bytea NOT NULL,
    _dataid bytea NOT NULL,
    _position numeric(9,0) NOT NULL,
    _content bytea NOT NULL
);
ALTER TABLE ONLY public._datahistoryqueue0 ALTER COLUMN _metadataid SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistoryqueue0 ALTER COLUMN _dataid SET STORAGE PLAIN;
CREATE TABLE public._datahistorysettings (
    _metadataid bytea NOT NULL,
    _content bytea NOT NULL
);
ALTER TABLE ONLY public._datahistorysettings ALTER COLUMN _metadataid SET STORAGE PLAIN;
CREATE TABLE public._datahistoryversions (
    _historydataid bytea NOT NULL,
    _versionnumber numeric(9,0) NOT NULL,
    _metadataversionnumber numeric(9,0) NOT NULL,
    _date timestamp without time zone NOT NULL,
    _changetype numeric(1,0) NOT NULL,
    _userid bytea NOT NULL,
    _username public.mvarchar(256) NOT NULL,
    _userfullname public.mvarchar(256) NOT NULL,
    _comment public.mvarchar(1024) NOT NULL,
    _transaction bytea NOT NULL,
    _node_type bytea NOT NULL,
    _node_rtref bytea NOT NULL,
    _node_rrref bytea NOT NULL,
    _content bytea NOT NULL
);
ALTER TABLE ONLY public._datahistoryversions ALTER COLUMN _historydataid SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistoryversions ALTER COLUMN _userid SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistoryversions ALTER COLUMN _transaction SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistoryversions ALTER COLUMN _node_type SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistoryversions ALTER COLUMN _node_rtref SET STORAGE PLAIN;
ALTER TABLE ONLY public._datahistoryversions ALTER COLUMN _node_rrref SET STORAGE PLAIN;
CREATE TABLE public._dbcopies (
    _copyid bytea NOT NULL,
    _copyname public.mvarchar(256) NOT NULL,
    _useintaccelerator boolean NOT NULL,
    _repltype integer NOT NULL,
    _dbtype integer NOT NULL,
    _dbserver public.mvarchar(256) NOT NULL,
    _dbname public.mvarchar(256) NOT NULL,
    _dbuser public.mvarchar(256) NOT NULL,
    _dbpassword public.mvarchar(256) NOT NULL,
    _createdb boolean NOT NULL,
    _version numeric(9,0) NOT NULL,
    _storagevariant numeric(1,0) NOT NULL
);
ALTER TABLE ONLY public._dbcopies ALTER COLUMN _copyid SET STORAGE PLAIN;
CREATE TABLE public._dbcopiesinfobaseuse (
    _id bytea NOT NULL,
    _description public.mvarchar(256) NOT NULL
);
ALTER TABLE ONLY public._dbcopiesinfobaseuse ALTER COLUMN _id SET STORAGE PLAIN;
CREATE TABLE public._dbcopiesinitiallast (
    _copyid bytea NOT NULL,
    _tablename public.mvarchar(256) NOT NULL,
    _blocknum integer NOT NULL,
    _firstkey bytea,
    _lastkey bytea,
    _blockstate integer NOT NULL
);
ALTER TABLE ONLY public._dbcopiesinitiallast ALTER COLUMN _copyid SET STORAGE PLAIN;
CREATE SEQUENCE public._dbcopiesinitiallast__blocknum_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
    CYCLE;
ALTER SEQUENCE public._dbcopiesinitiallast__blocknum_seq OWNED BY public._dbcopiesinitiallast._blocknum;
CREATE TABLE public._dbcopiessettings (
    _copyid bytea NOT NULL,
    _copycontent bytea NOT NULL,
    _copyschema bytea NOT NULL,
    _version numeric(9,0) NOT NULL
);
ALTER TABLE ONLY public._dbcopiessettings ALTER COLUMN _copyid SET STORAGE PLAIN;
CREATE TABLE public._dbcopiestablesstates (
    _copyid bytea NOT NULL,
    _tablename public.mvarchar(256) NOT NULL,
    _tablestate integer NOT NULL,
    _trnum integer
);
ALTER TABLE ONLY public._dbcopiestablesstates ALTER COLUMN _copyid SET STORAGE PLAIN;
CREATE TABLE public._dbcopiestrchanges (
    _copyid bytea NOT NULL,
    _tablename public.mvarchar(256) NOT NULL,
    _trnum integer NOT NULL,
    _chid bytea NOT NULL
);
ALTER TABLE ONLY public._dbcopiestrchanges ALTER COLUMN _copyid SET STORAGE PLAIN;
ALTER TABLE ONLY public._dbcopiestrchanges ALTER COLUMN _chid SET STORAGE PLAIN;
CREATE TABLE public._dbcopiestrchobj (
    _chid bytea NOT NULL,
    _chobj bytea
);
ALTER TABLE ONLY public._dbcopiestrchobj ALTER COLUMN _chid SET STORAGE PLAIN;
CREATE TABLE public._dbcopiestrlogs (
    _trnum integer NOT NULL,
    _trtime timestamp without time zone NOT NULL,
    _trid bytea NOT NULL,
    _trlog bytea
);
ALTER TABLE ONLY public._dbcopiestrlogs ALTER COLUMN _trid SET STORAGE PLAIN;
CREATE SEQUENCE public._dbcopiestrlogs__trnum_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
    CYCLE;
ALTER SEQUENCE public._dbcopiestrlogs__trnum_seq OWNED BY public._dbcopiestrlogs._trnum;
CREATE TABLE public._dbcopiestrtables (
    _trnum integer,
    _trtime timestamp without time zone,
    _tablename public.mvarchar(256) NOT NULL
);
CREATE TABLE public._dbcopiesupdates (
    _copyid bytea NOT NULL,
    _trnum integer,
    _trtime timestamp without time zone,
    _updateid bytea,
    _lastupdateresult numeric(2,0),
    _lastupdateerror bytea
);
ALTER TABLE ONLY public._dbcopiesupdates ALTER COLUMN _copyid SET STORAGE PLAIN;
ALTER TABLE ONLY public._dbcopiesupdates ALTER COLUMN _updateid SET STORAGE PLAIN;
CREATE TABLE public._dbcopiesupdatestat (
    _copyid bytea NOT NULL,
    _updatetime timestamp without time zone NOT NULL,
    _tranpersec numeric(16,4) NOT NULL
);
ALTER TABLE ONLY public._dbcopiesupdatestat ALTER COLUMN _copyid SET STORAGE PLAIN;
CREATE TABLE public._dbcopiesupdatetablestat (
    _copyid bytea NOT NULL,
    _tablename public.mvarchar(256) NOT NULL,
    _updatetime timestamp without time zone NOT NULL,
    _transfertime numeric(10,0) NOT NULL,
    _isportion boolean NOT NULL
);
ALTER TABLE ONLY public._dbcopiesupdatetablestat ALTER COLUMN _copyid SET STORAGE PLAIN;
CREATE TABLE public._dbsegments (
    _segmentid bytea NOT NULL,
    _segmentname public.mvarchar(256) NOT NULL,
    _path public.mvarchar(256) NOT NULL
);
ALTER TABLE ONLY public._dbsegments ALTER COLUMN _segmentid SET STORAGE PLAIN;
CREATE TABLE public._dbsegmentsitems (
    _itemid public.mvarchar(256) NOT NULL,
    _segmentid bytea NOT NULL,
    _forindex boolean NOT NULL,
    _applied boolean NOT NULL
);
ALTER TABLE ONLY public._dbsegmentsitems ALTER COLUMN _segmentid SET STORAGE PLAIN;
CREATE TABLE public._defaultinternalsettings (
    _objectkey public.mvarchar(256) NOT NULL,
    _version bytea NOT NULL,
    _settingsdata bytea,
    _changedate timestamp without time zone
);
ALTER TABLE ONLY public._defaultinternalsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._defaultsystemsettings (
    _objectkey public.mvarchar(256) NOT NULL,
    _version bytea NOT NULL,
    _settingsdata bytea,
    _changedate timestamp without time zone
);
ALTER TABLE ONLY public._defaultsystemsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._dynlistsettings (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._dynlistsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._errorprocessingsettings (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._errorprocessingsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._extensionsinfo (
    _idrref bytea NOT NULL,
    _extensionorder numeric(9,0) NOT NULL,
    _extname public.mvarchar(255) NOT NULL,
    _updatetime timestamp without time zone NOT NULL,
    _extensionusepurpose numeric(2,0) NOT NULL,
    _extensionscope numeric(2,0) NOT NULL,
    _extensionzippedinfo bytea NOT NULL,
    _masternode public.mvarchar NOT NULL,
    _usedindistributedinfobase boolean NOT NULL,
    _version integer DEFAULT 0 NOT NULL
);
CREATE TABLE public._extensionsinfongs (
    _idrref bytea NOT NULL,
    _extensionorder numeric(9,0) NOT NULL,
    _extname public.mvarchar(255) NOT NULL,
    _updatetime timestamp without time zone NOT NULL,
    _extensionusepurpose numeric(2,0) NOT NULL,
    _extensionscope numeric(2,0) NOT NULL,
    _extensionzippedinfo bytea NOT NULL,
    _masternode public.mvarchar NOT NULL,
    _usedindistributedinfobase boolean NOT NULL,
    _version integer DEFAULT 0 NOT NULL
);
CREATE TABLE public._extensionsrestruct (
    _extdataid bytea NOT NULL,
    _restructdata bytea NOT NULL,
    _restructdataint numeric(9,0) NOT NULL,
    _restructdatatype numeric(9,0) NOT NULL
);
ALTER TABLE ONLY public._extensionsrestruct ALTER COLUMN _extdataid SET STORAGE PLAIN;
CREATE TABLE public._extensionsrestructngs (
    _extdataid bytea NOT NULL,
    _restructdata bytea NOT NULL,
    _restructdataint numeric(9,0) NOT NULL,
    _restructdatatype numeric(9,0) NOT NULL
);
ALTER TABLE ONLY public._extensionsrestructngs ALTER COLUMN _extdataid SET STORAGE PLAIN;
CREATE TABLE public._frmdtsettings (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._frmdtsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._internalsettings (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._internalsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._mobileclientdataexchange (
    _id bytea NOT NULL,
    _version numeric(2,0) NOT NULL,
    _type numeric(2,0) NOT NULL,
    _data bytea,
    _date timestamp without time zone NOT NULL
);
ALTER TABLE ONLY public._mobileclientdataexchange ALTER COLUMN _id SET STORAGE PLAIN;
CREATE TABLE public._odatasettings (
    _metadataobjectuuid bytea NOT NULL
);
ALTER TABLE ONLY public._odatasettings ALTER COLUMN _metadataobjectuuid SET STORAGE PLAIN;
CREATE TABLE public._refopt (
    _mdid bytea NOT NULL,
    _extid bytea NOT NULL,
    _pdupdmode numeric(1,0) NOT NULL
);
ALTER TABLE ONLY public._refopt ALTER COLUMN _mdid SET STORAGE PLAIN;
ALTER TABLE ONLY public._refopt ALTER COLUMN _extid SET STORAGE PLAIN;
CREATE TABLE public._repsettings (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._repsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._repvarsettings (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._repvarsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._sttgrammar (
    _grammar public.mvarchar(100) NOT NULL,
    _phrase public.mvarchar(100)
);
CREATE TABLE public._sttgrammarchecksum (
    _grammar public.mvarchar(100) NOT NULL,
    _checksum numeric(10,0) NOT NULL
);
CREATE TABLE public._sttmodels (
    _idrref bytea NOT NULL,
    _modelid bytea NOT NULL,
    _modelcompatibility numeric(5,0) NOT NULL,
    _acoustic public.mvarchar(100) NOT NULL,
    _acousticru public.mvarchar(100) NOT NULL,
    _languagemodel public.mvarchar(100) NOT NULL,
    _languagemodelru public.mvarchar(100) NOT NULL,
    _version public.mvarchar(100) NOT NULL,
    _language public.mvarchar(2) NOT NULL,
    _samplerate numeric(5,0) NOT NULL
);
ALTER TABLE ONLY public._sttmodels ALTER COLUMN _modelid SET STORAGE PLAIN;
CREATE TABLE public._sttmodelsdesc (
    _idrref bytea NOT NULL,
    _modelrref bytea NOT NULL
);
CREATE TABLE public._sttmodelsdesc_acoustic (
    _sttmodelsdesc_idrref bytea NOT NULL,
    _keyfield bytea NOT NULL,
    _language public.mchar(2) NOT NULL,
    _description public.mvarchar NOT NULL
);
CREATE TABLE public._sttmodelsdesc_descr (
    _sttmodelsdesc_idrref bytea NOT NULL,
    _keyfield bytea NOT NULL,
    _language public.mchar(2) NOT NULL,
    _description public.mvarchar NOT NULL
);
CREATE TABLE public._sttmodelsdesc_langmodel (
    _sttmodelsdesc_idrref bytea NOT NULL,
    _keyfield bytea NOT NULL,
    _language public.mchar(2) NOT NULL,
    _description public.mvarchar NOT NULL
);
CREATE TABLE public._sttsettings (
    _token public.mvarchar(100) NOT NULL,
    _host public.mvarchar(100)
);
CREATE TABLE public._systemsettings (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._systemsettings ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._urlexternaldata (
    _userid public.mvarchar NOT NULL,
    _objectkey public.mvarchar(256) NOT NULL,
    _settingskey public.mvarchar NOT NULL,
    _version bytea NOT NULL,
    _settingspresentation public.mvarchar(256),
    _settingsdata bytea,
    _changedate timestamp without time zone,
    _useridhash numeric(10,0) NOT NULL,
    _settingskeyhash numeric(10,0) NOT NULL
);
ALTER TABLE ONLY public._urlexternaldata ALTER COLUMN _version SET STORAGE PLAIN;
CREATE TABLE public._usersworkhistory (
    _id bytea NOT NULL,
    _userid bytea NOT NULL,
    _url public.mvarchar NOT NULL,
    _date timestamp without time zone NOT NULL,
    _urlhash numeric(10,0) NOT NULL,
    _ecsactivity boolean
);
ALTER TABLE ONLY public._usersworkhistory ALTER COLUMN _id SET STORAGE PLAIN;
ALTER TABLE ONLY public._usersworkhistory ALTER COLUMN _userid SET STORAGE PLAIN;
CREATE TABLE public._websocketclients (
    _id bytea NOT NULL,
    _wsckey public.mvarchar(100) NOT NULL,
    _metadataid bytea NOT NULL,
    _serverurl public.mvarchar(255) NOT NULL,
    _predefined boolean NOT NULL,
    _connectionparameters bytea NOT NULL,
    _ibusername public.mvarchar(100),
    _autoconnect boolean NOT NULL
);
ALTER TABLE ONLY public._websocketclients ALTER COLUMN _id SET STORAGE PLAIN;
ALTER TABLE ONLY public._websocketclients ALTER COLUMN _metadataid SET STORAGE PLAIN;
CREATE TABLE public._yearoffset (
    ofset integer NOT NULL
);
CREATE TABLE public.binarydata (
    f_key bytea NOT NULL,
    f_off numeric(18,0) NOT NULL,
    f_num numeric(18,0) NOT NULL,
    f_data bytea NOT NULL
);
ALTER TABLE ONLY public.binarydata ALTER COLUMN f_key SET STORAGE PLAIN;
CREATE TABLE public.binarydatastoragecontent (
    f_key bytea NOT NULL,
    f_type public.mchar(16) NOT NULL,
    f_parent bytea NOT NULL,
    f_id1 bytea NOT NULL,
    f_id2 bytea NOT NULL,
    f_id3 bytea NOT NULL,
    f_id4 bytea NOT NULL,
    f_id5 bytea NOT NULL,
    f_id6 bytea NOT NULL,
    f_str1 public.mchar(80) NOT NULL,
    f_num1 numeric(18,0) NOT NULL,
    f_num2 numeric(18,0) NOT NULL,
    f_num3 numeric(18,0) NOT NULL,
    f_num4 numeric(18,0) NOT NULL,
    f_num5 numeric(18,0) NOT NULL,
    f_vstr1 public.mvarchar NOT NULL,
    f_vstr2 public.mvarchar NOT NULL,
    f_vstr3 public.mvarchar NOT NULL,
    f_vstr4 public.mvarchar NOT NULL
);
ALTER TABLE ONLY public.binarydatastoragecontent ALTER COLUMN f_key SET STORAGE PLAIN;
ALTER TABLE ONLY public.binarydatastoragecontent ALTER COLUMN f_parent SET STORAGE PLAIN;
ALTER TABLE ONLY public.binarydatastoragecontent ALTER COLUMN f_id1 SET STORAGE PLAIN;
ALTER TABLE ONLY public.binarydatastoragecontent ALTER COLUMN f_id2 SET STORAGE PLAIN;
ALTER TABLE ONLY public.binarydatastoragecontent ALTER COLUMN f_id3 SET STORAGE PLAIN;
ALTER TABLE ONLY public.binarydatastoragecontent ALTER COLUMN f_id4 SET STORAGE PLAIN;
ALTER TABLE ONLY public.binarydatastoragecontent ALTER COLUMN f_id5 SET STORAGE PLAIN;
ALTER TABLE ONLY public.binarydatastoragecontent ALTER COLUMN f_id6 SET STORAGE PLAIN;
CREATE TABLE public.binarydatastorageversion (
    storageid bytea NOT NULL,
    version timestamp without time zone NOT NULL
);
ALTER TABLE ONLY public.binarydatastorageversion ALTER COLUMN storageid SET STORAGE PLAIN;
CREATE TABLE public.config (
    filename public.mvarchar(128) NOT NULL,
    creation timestamp without time zone NOT NULL,
    modified timestamp without time zone NOT NULL,
    attributes integer NOT NULL,
    datasize bigint NOT NULL,
    binarydata bytea NOT NULL,
    partno integer NOT NULL
);
CREATE TABLE public.configcas (
    filename public.mvarchar(128) NOT NULL,
    creation timestamp without time zone NOT NULL,
    modified timestamp without time zone NOT NULL,
    attributes integer NOT NULL,
    datasize bigint NOT NULL,
    binarydata bytea NOT NULL,
    partno integer NOT NULL
);
CREATE TABLE public.configcassave (
    filename public.mvarchar(128) NOT NULL,
    creation timestamp without time zone NOT NULL,
    modified timestamp without time zone NOT NULL,
    attributes integer NOT NULL,
    datasize bigint NOT NULL,
    binarydata bytea NOT NULL,
    partno integer NOT NULL
);
CREATE TABLE public.configsave (
    filename public.mvarchar(128) NOT NULL,
    creation timestamp without time zone NOT NULL,
    modified timestamp without time zone NOT NULL,
    attributes integer NOT NULL,
    datasize bigint NOT NULL,
    binarydata bytea NOT NULL,
    partno integer NOT NULL
);
CREATE TABLE public.dbschema (
    serializeddata bytea NOT NULL
);
CREATE TABLE public.depotfiles (
    filename public.mvarchar(128) NOT NULL,
    creation timestamp without time zone NOT NULL,
    modified timestamp without time zone NOT NULL,
    attributes integer NOT NULL,
    datasize bigint NOT NULL,
    binarydata bytea NOT NULL,
    partno integer NOT NULL
);
CREATE TABLE public.externalbindatastrgsblist (
    storageid bytea NOT NULL,
    blobid bytea NOT NULL,
    "timestamp" timestamp without time zone NOT NULL,
    blobsize numeric(10,0) NOT NULL,
    isdeleted boolean NOT NULL
);
ALTER TABLE ONLY public.externalbindatastrgsblist ALTER COLUMN storageid SET STORAGE PLAIN;
ALTER TABLE ONLY public.externalbindatastrgsblist ALTER COLUMN blobid SET STORAGE PLAIN;
CREATE TABLE public.externalbindatastrgslist (
    storageid bytea NOT NULL,
    name public.mchar(80) NOT NULL,
    connectionsettings_url public.mvarchar NOT NULL,
    connectionsettings_urltype numeric(1,0) NOT NULL,
    accessid public.mvarchar NOT NULL,
    secretkey public.mvarchar NOT NULL,
    region public.mvarchar NOT NULL,
    minwritedatasize numeric(18,0) NOT NULL,
    enablewrite boolean NOT NULL,
    isdeleted boolean NOT NULL
);
ALTER TABLE ONLY public.externalbindatastrgslist ALTER COLUMN storageid SET STORAGE PLAIN;
CREATE TABLE public.files (
    filename public.mvarchar(128) NOT NULL,
    creation timestamp without time zone NOT NULL,
    modified timestamp without time zone NOT NULL,
    attributes integer NOT NULL,
    datasize bigint NOT NULL,
    binarydata bytea NOT NULL,
    partno integer NOT NULL
);
CREATE TABLE public.ibversion (
    ibversion integer NOT NULL,
    platformversionreq integer NOT NULL
);
CREATE TABLE public.params (
    filename public.mvarchar(128) NOT NULL,
    creation timestamp without time zone NOT NULL,
    modified timestamp without time zone NOT NULL,
    attributes integer NOT NULL,
    datasize bigint NOT NULL,
    binarydata bytea NOT NULL,
    partno integer NOT NULL
);
CREATE TABLE public.schemastorage (
    schemaid integer NOT NULL,
    status integer NOT NULL,
    currentschema bytea NOT NULL,
    newgencreated bytea NOT NULL,
    newgendropped bytea NOT NULL
);
CREATE TABLE public.v8cmsdpwds (
    pwdhash public.mvarchar(256) NOT NULL
);
CREATE TABLE public.v8userpwdplcs (
    name public.mvarchar(64) NOT NULL,
    data bytea NOT NULL
);
CREATE TABLE public.v8users (
    id bytea NOT NULL,
    name public.mvarchar(64) NOT NULL,
    descr public.mvarchar(128) NOT NULL,
    osname public.mvarchar(128),
    changed timestamp without time zone NOT NULL,
    rolesid numeric(10,0) NOT NULL,
    show boolean NOT NULL,
    data bytea NOT NULL,
    eauth boolean,
    admrole boolean,
    ussprh numeric(10,0),
    email public.mvarchar(128)
);
ALTER TABLE ONLY public.v8users ALTER COLUMN id SET STORAGE PLAIN;
CREATE TABLE public.v8usersmatkeys (
    id bytea NOT NULL,
    providersh public.mvarchar(128) NOT NULL,
    matkeysh public.mvarchar(128) NOT NULL,
    data bytea NOT NULL
);
ALTER TABLE ONLY public.v8usersmatkeys ALTER COLUMN id SET STORAGE PLAIN;
ALTER TABLE ONLY public._dbcopiesinitiallast ALTER COLUMN _blocknum SET DEFAULT nextval('public._dbcopiesinitiallast__blocknum_seq'::regclass);
ALTER TABLE ONLY public._dbcopiestrlogs ALTER COLUMN _trnum SET DEFAULT nextval('public._dbcopiestrlogs__trnum_seq'::regclass);
CREATE INDEX _accopt_1 ON public._accopt USING btree (_mdid, _extid);
CREATE INDEX _chrcopt_1 ON public._chrcopt USING btree (_mdid, _extid);
CREATE INDEX _ckindsopt_1 ON public._ckindsopt USING btree (_mdid, _extid);
CREATE INDEX _commonsettings_1 ON public._commonsettings USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._commonsettings CLUSTER ON _commonsettings_1;
CREATE UNIQUE INDEX _datahistoryafterwritequeue_1 ON public._datahistoryafterwritequeue USING btree (_metadataid, _historydataid, _versionnumber);
ALTER TABLE public._datahistoryafterwritequeue CLUSTER ON _datahistoryafterwritequeue_1;
CREATE INDEX _datahistorylatestversions_1 ON public._datahistorylatestversions USING btree (_metadataid, _dataid);
ALTER TABLE public._datahistorylatestversions CLUSTER ON _datahistorylatestversions_1;
CREATE UNIQUE INDEX _datahistorymetadata_1 ON public._datahistorymetadata USING btree (_metadataid, _issettings, _isactual, _metadataversionnumber, _isextensions);
ALTER TABLE public._datahistorymetadata CLUSTER ON _datahistorymetadata_1;
CREATE UNIQUE INDEX _datahistorymetadata_2 ON public._datahistorymetadata USING btree (_metadataid, _metadataversionnumber);
CREATE UNIQUE INDEX _datahistoryqueue0_1 ON public._datahistoryqueue0 USING btree (_metadataid, _dataid, _position);
ALTER TABLE public._datahistoryqueue0 CLUSTER ON _datahistoryqueue0_1;
CREATE UNIQUE INDEX _datahistoryversions_1 ON public._datahistoryversions USING btree (_historydataid, _versionnumber);
ALTER TABLE public._datahistoryversions CLUSTER ON _datahistoryversions_1;
CREATE UNIQUE INDEX _dbcopies_1 ON public._dbcopies USING btree (_copyid, _copyname);
ALTER TABLE public._dbcopies CLUSTER ON _dbcopies_1;
CREATE UNIQUE INDEX _dbcopiesinitiallast_1 ON public._dbcopiesinitiallast USING btree (_copyid, _tablename, _blocknum);
ALTER TABLE public._dbcopiesinitiallast CLUSTER ON _dbcopiesinitiallast_1;
CREATE UNIQUE INDEX _dbcopiestablesstates_1 ON public._dbcopiestablesstates USING btree (_copyid, _tablename);
ALTER TABLE public._dbcopiestablesstates CLUSTER ON _dbcopiestablesstates_1;
CREATE INDEX _dbcopiestrchanges_1 ON public._dbcopiestrchanges USING btree (_copyid, _tablename, _trnum);
ALTER TABLE public._dbcopiestrchanges CLUSTER ON _dbcopiestrchanges_1;
CREATE UNIQUE INDEX _dbcopiestrtables_1 ON public._dbcopiestrtables USING btree (_tablename, _trnum, _trtime);
ALTER TABLE public._dbcopiestrtables CLUSTER ON _dbcopiestrtables_1;
CREATE UNIQUE INDEX _dbcopiesupdates_1 ON public._dbcopiesupdates USING btree (_copyid, _trnum);
ALTER TABLE public._dbcopiesupdates CLUSTER ON _dbcopiesupdates_1;
CREATE UNIQUE INDEX _dbsegmentsitems_1 ON public._dbsegmentsitems USING btree (_itemid, _forindex, _applied);
ALTER TABLE public._dbsegmentsitems CLUSTER ON _dbsegmentsitems_1;
CREATE INDEX _dbsegmentsitems_2 ON public._dbsegmentsitems USING btree (_segmentid, _forindex);
CREATE INDEX _dynlistsettings_1 ON public._dynlistsettings USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._dynlistsettings CLUSTER ON _dynlistsettings_1;
CREATE INDEX _errorprocessingsettings_1 ON public._errorprocessingsettings USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._errorprocessingsettings CLUSTER ON _errorprocessingsettings_1;
CREATE INDEX _extensionsrestruct_2 ON public._extensionsrestruct USING btree (_extdataid, _restructdatatype);
CREATE INDEX _extensionsrestructngs_2 ON public._extensionsrestructngs USING btree (_extdataid, _restructdatatype);
CREATE INDEX _frmdtsettings_1 ON public._frmdtsettings USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._frmdtsettings CLUSTER ON _frmdtsettings_1;
CREATE INDEX _internalsettings_1 ON public._internalsettings USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._internalsettings CLUSTER ON _internalsettings_1;
CREATE INDEX _refopt_1 ON public._refopt USING btree (_mdid, _extid);
CREATE INDEX _repsettings_1 ON public._repsettings USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._repsettings CLUSTER ON _repsettings_1;
CREATE INDEX _repvarsettings_1 ON public._repvarsettings USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._repvarsettings CLUSTER ON _repvarsettings_1;
CREATE UNIQUE INDEX _sttmodelsdesc_acoustic_sk ON public._sttmodelsdesc_acoustic USING btree (_sttmodelsdesc_idrref, _keyfield);
ALTER TABLE public._sttmodelsdesc_acoustic CLUSTER ON _sttmodelsdesc_acoustic_sk;
CREATE UNIQUE INDEX _sttmodelsdesc_descr_sk ON public._sttmodelsdesc_descr USING btree (_sttmodelsdesc_idrref, _keyfield);
ALTER TABLE public._sttmodelsdesc_descr CLUSTER ON _sttmodelsdesc_descr_sk;
CREATE UNIQUE INDEX _sttmodelsdesc_langmodel_sk ON public._sttmodelsdesc_langmodel USING btree (_sttmodelsdesc_idrref, _keyfield);
ALTER TABLE public._sttmodelsdesc_langmodel CLUSTER ON _sttmodelsdesc_langmodel_sk;
CREATE INDEX _systemsettings_1 ON public._systemsettings USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._systemsettings CLUSTER ON _systemsettings_1;
CREATE INDEX _urlexternaldata_1 ON public._urlexternaldata USING btree (_useridhash, _objectkey, _settingskeyhash, _version);
ALTER TABLE public._urlexternaldata CLUSTER ON _urlexternaldata_1;
CREATE INDEX _usersworkhistory_2 ON public._usersworkhistory USING btree (_userid, _date);
CREATE INDEX _usersworkhistory_3 ON public._usersworkhistory USING btree (_userid, _urlhash, _date);
ALTER TABLE public._usersworkhistory CLUSTER ON _usersworkhistory_3;
CREATE UNIQUE INDEX binarydataind ON public.binarydata USING btree (f_key, f_off);
CREATE INDEX byeauth ON public.v8users USING btree (admrole, eauth);
CREATE INDEX bymatkey ON public.v8usersmatkeys USING btree (providersh, matkeysh);
ALTER TABLE ONLY public.config
    ADD CONSTRAINT config_pkey PRIMARY KEY (filename, partno);
ALTER TABLE ONLY public.configcas
    ADD CONSTRAINT configcas_pkey PRIMARY KEY (filename, partno);
ALTER TABLE ONLY public.configcassave
    ADD CONSTRAINT configcassave_pkey PRIMARY KEY (filename, partno);
ALTER TABLE ONLY public.configsave
    ADD CONSTRAINT configsave_pkey PRIMARY KEY (filename, partno);
ALTER TABLE ONLY public.depotfiles
    ADD CONSTRAINT depotfiles_pkey PRIMARY KEY (filename, partno);
CREATE UNIQUE INDEX externalbindatastrgsblistind ON public.externalbindatastrgsblist USING btree (storageid, blobid);
ALTER TABLE ONLY public.files
    ADD CONSTRAINT files_pkey PRIMARY KEY (filename, partno);
ALTER TABLE ONLY public.params
    ADD CONSTRAINT params_pkey PRIMARY KEY (filename, partno);
ALTER TABLE ONLY public._extensionsinfo
    ADD CONSTRAINT _extensionsinfo_pkey PRIMARY KEY (_idrref);
ALTER TABLE ONLY public._extensionsinfongs
    ADD CONSTRAINT _extensionsinfongs_pkey PRIMARY KEY (_idrref);
ALTER TABLE ONLY public._sttmodels
    ADD CONSTRAINT _sttmodels_pkey PRIMARY KEY (_idrref);
ALTER TABLE ONLY public._sttmodelsdesc
    ADD CONSTRAINT _sttmodelsdesc_pkey PRIMARY KEY (_idrref);
ALTER TABLE ONLY public.schemastorage
    ADD CONSTRAINT schemastorage_pkey PRIMARY KEY (schemaid);
ALTER TABLE ONLY public.v8cmsdpwds
    ADD CONSTRAINT v8cmsdpwds_pkey PRIMARY KEY (pwdhash);
ALTER TABLE ONLY public.v8users
    ADD CONSTRAINT v8users_pkey PRIMARY KEY (id);
CREATE UNIQUE INDEX _datahistorysettings_1 ON public._datahistorysettings USING btree (_metadataid);
ALTER TABLE public._datahistorysettings CLUSTER ON _datahistorysettings_1;
CREATE INDEX _dbcopiessettings_1 ON public._dbcopiessettings USING btree (_copyid);
ALTER TABLE public._dbcopiessettings CLUSTER ON _dbcopiessettings_1;
CREATE UNIQUE INDEX _dbcopiestrchobj_1 ON public._dbcopiestrchobj USING btree (_chid);
ALTER TABLE public._dbcopiestrchobj CLUSTER ON _dbcopiestrchobj_1;
CREATE UNIQUE INDEX _dbcopiestrlogs_1 ON public._dbcopiestrlogs USING btree (_trnum);
ALTER TABLE public._dbcopiestrlogs CLUSTER ON _dbcopiestrlogs_1;
CREATE UNIQUE INDEX _dbcopiestrlogs_2 ON public._dbcopiestrlogs USING btree (_trid);
CREATE INDEX _dbcopiestrtables_2 ON public._dbcopiestrtables USING btree (_trnum);
CREATE UNIQUE INDEX _dbsegments_1 ON public._dbsegments USING btree (_segmentname);
ALTER TABLE public._dbsegments CLUSTER ON _dbsegments_1;
CREATE UNIQUE INDEX _dbsegments_2 ON public._dbsegments USING btree (_segmentid);
CREATE INDEX _defaultinternalsettings_1 ON public._defaultinternalsettings USING btree (_objectkey);
ALTER TABLE public._defaultinternalsettings CLUSTER ON _defaultinternalsettings_1;
CREATE INDEX _defaultsystemsettings_1 ON public._defaultsystemsettings USING btree (_objectkey);
ALTER TABLE public._defaultsystemsettings CLUSTER ON _defaultsystemsettings_1;
CREATE INDEX _extensionsrestruct_1 ON public._extensionsrestruct USING btree (_extdataid);
CREATE INDEX _extensionsrestructngs_1 ON public._extensionsrestructngs USING btree (_extdataid);
CREATE INDEX _mobileclientdataexchange_1 ON public._mobileclientdataexchange USING btree (_id);
CREATE INDEX _sttgrammar_1 ON public._sttgrammar USING btree (_grammar);
CREATE UNIQUE INDEX _sttgrammarchecksum_1 ON public._sttgrammarchecksum USING btree (_grammar);
CREATE UNIQUE INDEX _sttmodels_1 ON public._sttmodels USING btree (_modelid);
CREATE UNIQUE INDEX _sttmodelsdesc_1 ON public._sttmodelsdesc USING btree (_modelrref);
CREATE UNIQUE INDEX _usersworkhistory_1 ON public._usersworkhistory USING btree (_id);
CREATE INDEX binarydataind2 ON public.binarydata USING btree (f_num);
CREATE UNIQUE INDEX binarydatastoragecontentind ON public.binarydatastoragecontent USING btree (f_key);
CREATE UNIQUE INDEX binarydatastorageversionind ON public.binarydatastorageversion USING btree (storageid);
CREATE INDEX bydescr ON public.v8users USING btree (descr);
CREATE INDEX byemail_v8users ON public.v8users USING btree (email);
CREATE INDEX byid ON public.v8usersmatkeys USING btree (id);
CREATE UNIQUE INDEX byname ON public.v8users USING btree (name);
CREATE UNIQUE INDEX byname_v8userpwdplcs ON public.v8userpwdplcs USING btree (name);
CREATE INDEX byosname ON public.v8users USING btree (osname);
CREATE INDEX byrolesid ON public.v8users USING btree (rolesid);
CREATE INDEX byshow ON public.v8users USING btree (show);
CREATE UNIQUE INDEX externalbindatastrgslistind ON public.externalbindatastrgslist USING btree (storageid);
